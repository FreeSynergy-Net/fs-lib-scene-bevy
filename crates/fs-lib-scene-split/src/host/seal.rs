//! Pattern: Allow-list – what the engine process may inherit from the host: a short list of environment names, nothing else.
//!
//! The engine parses files it did not write; whatever it inherits, a hostile file that takes it over can use. The list is data:
//! exact names, or a name ending in `*` for a family (`MESA_*`). A loader variable that injects code (`LD_PRELOAD`, `LD_AUDIT`)
//! is never in the list and no setting adds it (a floor, not a default).

use std::process::Command;

/// Never inherited, whatever the list says.
const NEVER: [&str; 3] = ["LD_PRELOAD", "LD_AUDIT", "LD_DEBUG_OUTPUT"];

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
                "LD_LIBRARY_PATH",
                "LIBGL_*",
                "MESA_*",
                "VK_*",
                "WGPU_*",
                "DRI_PRIME",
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
        !NEVER.contains(&name)
            && self.names.iter().any(|allowed| {
                allowed
                    .strip_suffix('*')
                    .map_or(allowed == name, |family| name.starts_with(family))
            })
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
        for name in [
            "XDG_RUNTIME_DIR",
            "MESA_SHADER_CACHE_DIR",
            "VK_ICD_FILENAMES",
            "WGPU_BACKEND",
        ] {
            assert!(seal.lets_pass(name), "{name}");
        }
        for name in [
            "PATH",
            "SSH_AUTH_SOCK",
            "AWS_SECRET_ACCESS_KEY",
            "LD_PRELOAD",
            "LD_AUDIT",
            "MESAX",
            "vk_x",
        ] {
            assert!(!seal.lets_pass(name), "{name}");
        }
        assert!(!Seal::of(&["LD_PRELOAD", "X"]).lets_pass("LD_PRELOAD"));
    }

    #[test]
    fn the_child_environment_is_cleared_first() {
        let mut command = Command::new("true");
        let env = [("PATH", "/bin"), ("VK_X", "1"), ("TOKEN", "s")]
            .map(|(a, b)| (a.to_owned(), b.to_owned()));
        Seal::default().apply(&mut command, env.into_iter());
        let kept: Vec<_> = command
            .get_envs()
            .filter_map(|(k, v)| v.map(|_| k.to_owned()))
            .collect();
        assert_eq!(kept, ["VK_X"]);
    }
}
