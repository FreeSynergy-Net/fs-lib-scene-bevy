//! Pattern: Value Object – what a confinement really did. Said at the start of the runner: a missing rule is never silent.

/// What took effect and what did not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// The way that was used (a name).
    pub way: &'static str,
    /// The level of the system's confinement that was reached (`None`: none).
    pub level: Option<u8>,
    /// The rules that are in force.
    pub enforced: Vec<String>,
    /// The rules that are NOT in force, and why (the system is older, or the way has none).
    pub missing: Vec<(&'static str, &'static str)>,
    /// What this way of confining can never cover, always said (not a failure of this start).
    pub not_covered: Vec<&'static str>,
    /// Other things worth saying (a path a floor left out).
    pub notes: Vec<String>,
}

impl Report {
    /// Nothing is confined; `why` says it.
    #[must_use]
    pub fn nothing(why: &'static str) -> Self {
        Self {
            way: "none",
            level: None,
            enforced: Vec::new(),
            missing: vec![("everything", why)],
            not_covered: Vec::new(),
            notes: Vec::new(),
        }
    }

    /// Whether every rule the plan asks for is in force.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.missing.is_empty()
    }

    /// One line for the start report of the runner.
    #[must_use]
    pub fn say(&self) -> String {
        let level = self
            .level
            .map_or_else(|| "none".to_owned(), |l| l.to_string());
        let missing: Vec<String> = self
            .missing
            .iter()
            .map(|(rule, why)| format!("{rule} ({why})"))
            .collect();
        let notes = if self.notes.is_empty() {
            String::new()
        } else {
            format!("; notes: {}", self.notes.join(", "))
        };
        let not_covered = if self.not_covered.is_empty() {
            String::new()
        } else {
            format!(
                "; NEVER covered by this way: {}",
                self.not_covered.join(", ")
            )
        };
        format!(
            "confinement {}: level {level}; in force: {}; NOT in force: {}{not_covered}{notes}",
            self.way,
            if self.enforced.is_empty() {
                "nothing".to_owned()
            } else {
                self.enforced.join(", ")
            },
            if missing.is_empty() {
                "nothing".to_owned()
            } else {
                missing.join(", ")
            },
        )
    }
}
