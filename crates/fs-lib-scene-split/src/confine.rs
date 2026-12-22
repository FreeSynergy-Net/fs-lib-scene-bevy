//! Pattern: Strategy (one per operating system) – what the engine process may reach once it has its line to the host.
//!
//! The engine parses files it did not write. When its decoder is taken over, what the process can reach is all that is left to
//! limit the harm: so, before the engine starts and before anything the host sends is parsed, the process puts itself into a
//! confinement of the operating system. What was ASKED is a [`Plan`] (data; the floors are in code); what was DONE is a
//! [`Report`] (never silent: a kernel that lacks a rule says so). Crate-private shape on purpose: it moves into the OS kernel
//! crate when a second user needs it (card at `fs-kernel-os`).

mod plan;
mod report;

#[cfg(target_os = "linux")]
mod landlock_way;

pub use plan::{Plan, Refused};
pub use report::Report;

/// Pattern: Strategy – one way to confine the running process.
pub(crate) trait Confinement {
    /// Put the running process into the confinement of `plan` (it cannot be undone), and say what took effect.
    ///
    /// # Errors
    /// [`Refused`]: the plan breaks a floor, the system is below the minimum the plan asks for, or the system refused.
    fn confine(&self, plan: &Plan) -> Result<Report, Refused>;
}

#[cfg_attr(target_os = "linux", allow(dead_code))]
/// Pattern: Null Object – where no confinement exists yet: confines nothing and SAYS so in the report.
pub(crate) struct NullConfinement(pub(crate) &'static str);

impl Confinement for NullConfinement {
    fn confine(&self, plan: &Plan) -> Result<Report, Refused> {
        plan.check()?;
        plan.minimum_met(None)?;
        Ok(Report::nothing(self.0))
    }
}

/// Confine the running process with the way of this operating system.
///
/// # Errors
/// [`Refused`]: see [`Confinement::confine`].
pub fn confine_engine(plan: &Plan) -> Result<Report, Refused> {
    #[cfg(target_os = "linux")]
    {
        let memory = landlock_way::limit_memory(plan)?;
        let mut report = landlock_way::Landlock.confine(plan)?;
        report.enforced.push(memory);
        Ok(report)
    }
    #[cfg(not(target_os = "linux"))]
    {
        NullConfinement("no confinement is built for this operating system yet").confine(plan)
    }
}
