//! Round 11 implementation-vs-model differential check for the approval gate.
//! Enumerates every base-rule x project-overlay x user-overlay combination
//! (96 rulesets) and compares `PermissionGate::check` with the reference
//! composition model from `bo-audit/harness/round11_state_explorer.py`.
use boc_core::permissions::{Decision, PermissionGate, PermissionOverlay, Rule};

fn model_combine(
    base: Decision,
    project: Option<Decision>,
    user: Option<Decision>,
    user_loosen: bool,
) -> Decision {
    // Mirrors PermissionOverlay::combine: any deny wins; any ask asks unless
    // base deny and no layer may loosen; allow only if some allow layer may
    // loosen; otherwise base stands.
    let present: Vec<(Option<Decision>, bool)> = [(project, false), (user, user_loosen)]
        .into_iter()
        .filter(|(d, _)| d.is_some())
        .collect();
    if present.iter().any(|(d, _)| *d == Some(Decision::Deny)) {
        return Decision::Deny;
    }
    if present.iter().any(|(d, _)| *d == Some(Decision::Ask)) {
        if base == Decision::Deny && !present.iter().any(|(_, loose)| *loose) {
            return Decision::Deny;
        }
        return Decision::Ask;
    }
    if present
        .iter()
        .any(|(d, loose)| *d == Some(Decision::Allow) && *loose)
    {
        return Decision::Allow;
    }
    base
}

fn ov(dec: Option<Decision>, can_loosen: bool) -> Option<PermissionOverlay> {
    let dec = dec?;
    Some(PermissionOverlay::new(
        vec![Rule::new("mytool", None, dec)],
        can_loosen,
    ))
}

#[test]
fn approval_gate_matches_reference_model_on_all_96_rulesets() {
    let mut checked = 0usize;
    for base in [Decision::Allow, Decision::Deny, Decision::Ask] {
        for project in [
            None,
            Some(Decision::Allow),
            Some(Decision::Deny),
            Some(Decision::Ask),
        ] {
            for user in [
                None,
                Some(Decision::Allow),
                Some(Decision::Deny),
                Some(Decision::Ask),
            ] {
                for user_loosen in [false, true] {
                    let mut gate = PermissionGate::new();
                    gate.set_rule("mytool", None, base).unwrap();
                    if let Some(ov) = ov(project, false) {
                        gate = gate.with_overlay(ov);
                    }
                    if let Some(ov) = ov(user, user_loosen) {
                        gate = gate.with_overlay(ov);
                    }
                    let got = gate.check("mytool", Some("detail"));
                    let want = model_combine(base, project, user, user_loosen);
                    assert_eq!(
                        got, want,
                        "base={base:?} project={project:?} user={user:?} user_loosen={user_loosen}"
                    );
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 96);
}
