//! Pattern: Adapter – Linux Landlock through the crate of its maintainers (safe API, no `unsafe` of ours).
//!
//! The process may read what the plan lists and use the device nodes it lists; it can write no file, open no TCP connection
//! (where the kernel has the network rules) and send no signal or abstract-socket message outside itself (where it has the
//! scope rules). `restrict_self` also sets `no_new_privs`. A rule the kernel lacks is left out and reported.

use landlock::{
    ABI, Access, AccessFs, AccessNet, LandlockStatus, Ruleset, RulesetAttr, RulesetCreatedAttr,
    RulesetStatus, Scope, path_beneath_rules,
};

use super::{Confinement, Plan, Refused, Report};

/// The highest level this way asks for; a lower system gets what it has, said in the report.
const ASKED: ABI = ABI::V10;
/// The levels at which the network and the scope rules begin.
const NETWORK_FROM: u8 = 4;
const SCOPE_FROM: u8 = 6;
const UNIX_FROM: u8 = 9;
const UDP_FROM: u8 = 10;
/// What Landlock has no rule for, at any level.
const NEVER_COVERED: [&str; 2] = [
    "raw and packet sockets, and creating any new socket (a seccomp filter is the card before the first tag)",
    "threads that ran before the confinement (refused: the process must have one thread)",
];

pub(super) struct Landlock;

fn system(why: &impl std::fmt::Display) -> Refused {
    Refused::System(why.to_string())
}

impl Confinement for Landlock {
    fn confine(&self, plan: &Plan) -> Result<Report, Refused> {
        let (read_paths, device_paths, gone) = plan.resolved()?;
        let running = threads()?;
        if running != 1 {
            return Err(Refused::Threads(running));
        }
        let read = AccessFs::from_read(ASKED);
        // Least rights (A4 D2, a floor in code): a device node is read (and a device folder listed: the graphics stack finds its card by
        // listing `/dev/dri`; without ReadDir the confined runner fell back to another renderer and the picture differed), written and sent
        // ioctl requests; nothing is made, removed,
        // truncated or re-linked beneath it (`from_read | from_write` would grant MakeReg, MakeDir, MakeSym, RemoveFile, RemoveDir,
        // Truncate and Refer under `/dev/dri`).
        let device =
            AccessFs::ReadFile | AccessFs::ReadDir | AccessFs::WriteFile | AccessFs::IoctlDev;
        let status = Ruleset::default()
            .handle_access(AccessFs::from_all(ASKED))
            .and_then(|set| set.handle_access(AccessNet::from_all(ASKED)))
            .and_then(|set| set.scope(Scope::from_all(ASKED)))
            .and_then(landlock::Ruleset::create)
            .map_err(|why| system(&why))?
            .add_rules(path_beneath_rules(&read_paths, read))
            .map_err(|why| system(&why))?
            .add_rules(path_beneath_rules(&device_paths, device))
            .map_err(|why| system(&why))?
            .restrict_self()
            .map_err(|why| system(&why))?;
        let level = match status.landlock {
            LandlockStatus::Available { effective_abi, .. } => Some(effective_abi as u8),
            LandlockStatus::NotEnabled | LandlockStatus::NotImplemented => None,
        };
        plan.minimum_met(level)?;
        let mut done = report(&status.ruleset, level, status.no_new_privs);
        done.notes.extend(
            plan.left_out
                .iter()
                .map(|path| format!("{} left out (a floor forbids reading it)", path.display())),
        );
        done.notes.extend(
            gone.iter()
                .map(|path| format!("{} left out (does not exist here)", path.display())),
        );
        Ok(done)
    }
}

/// Limit the data memory of the process (`RLIMIT_DATA`, not the address space) to what the plan allows.
pub(super) fn limit_memory(plan: &Plan) -> Result<String, Refused> {
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
    plan.check()?;
    let now = getrlimit(Resource::Data);
    // Only ever lower: a limit above the one the process already has would change nothing but the hard limit.
    let soft = now
        .current
        .map_or(plan.memory, |held| held.min(plan.memory));
    let limit = Rlimit {
        current: Some(soft),
        maximum: Some(soft),
    };
    setrlimit(Resource::Data, limit).map_err(|why| system(&why))?;
    Ok(format!("memory: data limited to {soft} bytes"))
}

/// How many threads this process runs (the entries of `/proc/self/task`).
fn threads() -> Result<usize, Refused> {
    std::fs::read_dir("/proc/self/task")
        .map(Iterator::count)
        .map_err(|why| system(&why))
}

fn report(ruleset: &RulesetStatus, level: Option<u8>, no_new_privs: bool) -> Report {
    let mut done = Report {
        way: "landlock",
        level,
        enforced: Vec::new(),
        missing: Vec::new(),
        not_covered: NEVER_COVERED.to_vec(),
        notes: Vec::new(),
    };
    let got = level.unwrap_or(0);
    if *ruleset == RulesetStatus::NotEnforced || got == 0 {
        done.missing.push((
            "everything",
            "the kernel has no Landlock or it is not enabled",
        ));
        return done;
    }
    done.enforced
        .push("files: read-only; devices read, write and ioctl only (nothing made, removed, truncated or re-linked)".into());
    let rules = [
        (NETWORK_FROM, "network: no TCP bind or connect", "tcp"),
        (
            SCOPE_FROM,
            "scope: no signal or abstract socket outside the process",
            "scope",
        ),
        (
            UNIX_FROM,
            "files: no connect to a pathname Unix socket",
            "unix",
        ),
        (UDP_FROM, "network: no UDP bind or send", "udp"),
    ];
    for (from, what, short) in rules {
        if got >= from {
            done.enforced.push(what.into());
        } else {
            done.missing
                .push((short, "the kernel's Landlock level is lower"));
        }
    }
    if no_new_privs {
        done.enforced.push("no new privileges".into());
    }
    done
}
