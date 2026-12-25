//! Budgets (`xtask/budgets/resource.toml`) and what breaks them.

/// A measured number over a limit that may not be passed.
#[derive(Debug, Clone, PartialEq)]
pub struct Break {
    pub id: String,
    pub rule: &'static str,
    pub limit: f64,
    pub value: f64,
}

/// One gate of PLAN.md §1.2.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Budget {
    pub id: String,
    pub hard: Option<f64>,
    pub goal: Option<f64>,
    pub ratchet: Option<f64>,
    /// The number does not depend on how fast or busy the machine is (`scope = "ci"`): CI fails on it. Any other only warns there.
    pub ci: bool,
    /// How far over the ratchet a number may go.
    pub slack: f64,
}

/// Reads the few lines of TOML the budgets need: `[id]` headers, `key = number`, `#` comments.
pub fn parse_budgets(text: &str) -> Result<Vec<Budget>, String> {
    let mut all: Vec<Budget> = Vec::new();
    for (at, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        if let Some(id) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            all.push(Budget {
                id: id.to_owned(),
                ..Budget::default()
            });
            continue;
        }
        // Anything else must be a known limit of the gate above it: a typing mistake never turns a gate off.
        let wrong = || format!("budgets line {}: {raw}", at + 1);
        let (key, value) = line.split_once('=').ok_or_else(wrong)?;
        let budget = all.last_mut().ok_or_else(wrong)?;
        if key.trim() == "scope" {
            budget.ci = match value.trim() {
                "\"ci\"" => true,
                "\"local\"" => false,
                _ => return Err(wrong()),
            };
            continue;
        }
        let value = value.trim().parse::<f64>().map_err(|_| wrong())?;
        match key.trim() {
            "hard" => budget.hard = Some(value),
            "goal" => budget.goal = Some(value),
            "ratchet" => budget.ratchet = Some(value),
            "slack" => budget.slack = value,
            _ => return Err(wrong()),
        }
    }
    Ok(all)
}

/// The budgets with a new ratchet for one gate; everything else stays as it is written.
pub fn with_ratchet(text: &str, id: &str, value: f64) -> Result<String, String> {
    let (mut out, mut inside, mut found) = (String::new(), false, false);
    for line in text.lines() {
        if line.starts_with('[') {
            inside = line.starts_with(&format!("[{id}]"));
        }
        // The old one goes; the new one stands right under the header.
        if inside && line.starts_with("ratchet") {
            continue;
        }
        out += line;
        out.push('\n');
        if inside && line.starts_with('[') {
            found = true;
            out += &format!("ratchet = {value}\n");
        }
    }
    found.then_some(out).ok_or_else(|| format!("no gate {id}"))
}

/// The limits that the measured numbers break. A missed goal is not one of them.
pub fn broken(budgets: &[Budget], measured: &[(String, f64)]) -> Vec<Break> {
    let mut found = Vec::new();
    for budget in budgets {
        for (_, value) in measured.iter().filter(|(id, _)| *id == budget.id) {
            let ratchet = budget.ratchet.map(|last| last + budget.slack);
            for (rule, limit) in [("hard", budget.hard), ("ratchet", ratchet)] {
                if let Some(limit) = limit.filter(|limit| value > limit) {
                    found.push(Break {
                        id: budget.id.clone(),
                        rule,
                        limit,
                        value: *value,
                    });
                }
            }
        }
    }
    found
}

/// Of the broken limits those that make the check fail: in CI (`in_ci`) only gates with the scope `ci`, elsewhere all.
pub fn failing<'a>(budgets: &[Budget], broken: &'a [Break], in_ci: bool) -> Vec<&'a Break> {
    let is_ci = |id: &str| budgets.iter().any(|budget| budget.id == id && budget.ci);
    broken.iter().filter(|b| !in_ci || is_ci(&b.id)).collect()
}

/// The value below which `share` of the sorted numbers lie (nearest rank); 0 for no numbers.
pub fn percentile(values: &[f64], share: f64) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = (share * sorted.len() as f64).ceil().max(1.0) as usize;
    sorted.get(rank - 1).copied().unwrap_or_default()
}

pub fn median(values: &[f64]) -> f64 {
    percentile(values, 0.5)
}
