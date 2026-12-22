//! Pattern: Allow-list – what the engine process may inherit from the host: a short list of environment names, nothing else.
//!
//! The engine parses files it did not write; whatever it inherits, a hostile file that takes it over can use. The list is data:
//! exact names only: a pattern (`VK_*`) would also pass the variables that make a loader or a driver load code from a path.

use std::process::Command;

/// Never inherited, whatever the list says.
const NEVER: [&str; 18] = [
    "LD_PRELOAD",
    "LD_AUDIT",
    "LD_DEBUG_OUTPUT",
    "LD_LIBRARY_PATH",
    "GLIBC_TUNABLES",
    "VK_LAYER_PATH",
    "VK_ADD_LAYER_PATH",
    "VK_INSTANCE_LAYERS",
    "VK_DRIVER_FILES",
    "VK_ICD_FILENAMES",
    "LIBGL_DRIVERS_PATH",
    "MESA_LOADER_DRIVER_OVERRIDE",
    "VK_IMPLICIT_LAYER_PATH",
    "VK_LOADER_LAYERS_ENABLE",
    "VK_ADD_DRIVER_FILES",
    "__EGL_VENDOR_LIBRARY_FILENAMES",
    "__EGL_VENDOR_LIBRARY_DIRS",
    "GBM_BACKENDS_PATH",
];

/// Pattern: Value Object – the names the engine process gets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seal {
    names: Vec<String>,
}

impl Default for Seal {
    /// What a graphics stack needs to find its driver, and nothing of the host's secrets.
    fn default() -> Self {
        Self {
            names: [
                "XDG_RUNTIME_DIR",
                "HOME",
                "XDG_DATA_HOME",
                "XDG_DATA_DIRS",
                "LIBGL_ALWAYS_SOFTWARE",
                "DRI_PRIME",
                "WGPU_BACKEND",
                "WGPU_ADAPTER_NAME",
                "WGPU_POWER_PREF",
            ]
            .map(String::from)
            .to_vec(),
        }
    }
}

impl Seal {
    /// A list of your own.
    #[must_use]
    pub fn of(names: &[&str]) -> Self {
        Self {
            names: names.iter().map(|n| (*n).to_owned()).collect(),
        }
    }

    /// Whether the name may be inherited.
    #[must_use]
    pub fn lets_pass(&self, name: &str) -> bool {
        !NEVER.contains(&name) && self.names.iter().any(|allowed| allowed == name)
    }

    /// The command gets the environment cleared and then only what passes, taken from `from`.
    pub(super) fn apply(
        &self,
        command: &mut Command,
        from: impl Iterator<Item = (String, String)>,
    ) {
        command.env_clear();
        for (name, value) in from {
            if self.lets_pass(&name) {
                command.env(name, value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_listed_names_pass_and_loader_injection_never() {
        let seal = Seal::default();
        for name in ["XDG_RUNTIME_DIR", "WGPU_BACKEND", "DRI_PRIME"] {
            assert!(seal.lets_pass(name), "{name}");
        }
        for name in [
            "PATH",
            "SSH_AUTH_SOCK",
            "AWS_SECRET_ACCESS_KEY",
            "LD_PRELOAD",
            "LD_AUDIT",
            "LD_LIBRARY_PATH",
            "GLIBC_TUNABLES",
            "VK_LAYER_PATH",
            "VK_ADD_LAYER_PATH",
            "VK_INSTANCE_LAYERS",
            "VK_DRIVER_FILES",
            "VK_ICD_FILENAMES",
            "LIBGL_DRIVERS_PATH",
            "MESA_LOADER_DRIVER_OVERRIDE",
            "VK_IMPLICIT_LAYER_PATH",
            "VK_LOADER_LAYERS_ENABLE",
            "VK_ADD_DRIVER_FILES",
            "__EGL_VENDOR_LIBRARY_FILENAMES",
            "__EGL_VENDOR_LIBRARY_DIRS",
            "GBM_BACKENDS_PATH",
            "VK_ANYTHING",
        ] {
            assert!(!seal.lets_pass(name), "{name}");
        }
        assert!(!Seal::of(&["LD_PRELOAD", "VK_LAYER_PATH", "X"]).lets_pass("VK_LAYER_PATH"));
        // A pattern is no pattern: it is a name that no variable has.
        assert!(!Seal::of(&["VK_*"]).lets_pass("VK_ANYTHING"));
    }

    #[test]
    fn the_child_environment_is_cleared_first() {
        let mut command = Command::new("true");
        let env = [("PATH", "/bin"), ("WGPU_BACKEND", "vulkan"), ("TOKEN", "s")]
            .map(|(a, b)| (a.to_owned(), b.to_owned()));
        Seal::default().apply(&mut command, env.into_iter());
        let kept: Vec<_> = command
            .get_envs()
            .filter_map(|(k, v)| v.map(|_| k.to_owned()))
            .collect();
        assert_eq!(kept, ["WGPU_BACKEND"]);
    }
}
