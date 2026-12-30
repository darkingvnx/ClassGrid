use classgrid_proto::control::{AppPolicy, AppRuleMatcher};

/// Metadata extracted from a newly launched process (via ETW Kernel-Process event).
#[derive(Debug, Clone)]
pub struct ProcessFingerprint {
    pub pid: u32,
    pub exe_path: String,
    pub original_filename: Option<String>,
    pub signer_org: Option<String>,
    pub sha256_hex: String,
    pub is_removable_or_temp: bool,
}

/// Evaluates whether a process should be ALLOWED (`true`) or TERMINATED (`false`).
/// Resists renaming `.exe` files by matching `OriginalFilename`, Authenticode Signer,
/// SHA-256 hash, and execution zone (USB/Temp).
pub fn evaluate_app_policy(policy: &AppPolicy, fp: &ProcessFingerprint) -> bool {
    let matched_rule = policy.rules.iter().any(|rule| match rule {
        AppRuleMatcher::OriginalFilename(name) => fp
            .original_filename
            .as_deref()
            .is_some_and(|orig| orig.eq_ignore_ascii_case(name)),
        AppRuleMatcher::SignerOrganization(org) => fp
            .signer_org
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case(org)),
        AppRuleMatcher::Sha256Hex(hash) => fp.sha256_hex.eq_ignore_ascii_case(hash),
        AppRuleMatcher::BlockRemovableAndTemp => fp.is_removable_or_temp,
    });

    if policy.whitelist_mode {
        // In exam/whitelist mode, block removable/temp unconditionally, otherwise require match
        if fp.is_removable_or_temp
            && policy
                .rules
                .iter()
                .any(|r| matches!(r, AppRuleMatcher::BlockRemovableAndTemp))
        {
            return false;
        }
        matched_rule
    } else {
        // In blacklist mode, allow unless matched
        !matched_rule
    }
}

/// Evaluates whether a DNS domain query is allowed under `NetPolicy` (supports `*.domain.com`).
pub fn evaluate_domain_policy(
    domain: &str,
    whitelist_mode: bool,
    rules: &[String],
) -> bool {
    let q = domain.trim().trim_end_matches('.').to_ascii_lowercase();
    let matched = rules.iter().any(|rule| {
        let r = rule.trim().trim_end_matches('.').to_ascii_lowercase();
        if let Some(suffix) = r.strip_prefix("*.") {
            q == suffix || q.ends_with(&format!(".{suffix}"))
        } else {
            q == r || q.ends_with(&format!(".{r}"))
        }
    });

    if whitelist_mode {
        matched
    } else {
        !matched
    }
}
