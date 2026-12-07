use qd_github::{ApiUsageSnapshot, RateLimit, RateLimitResource};

/// Effective state of one rate-limit budget at `now` (Unix seconds).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct EffectiveBudget {
    resource: RateLimitResource,
    remaining: u32,
    limit: u32,
    seconds_until_reset: u64,
}

impl EffectiveBudget {
    fn of(resource: RateLimitResource, raw: RateLimit, now: u64) -> Option<Self> {
        if raw.limit == 0 {
            return None;
        }
        let (remaining, seconds_until_reset) = if now >= raw.resets_at {
            (raw.limit, 0)
        } else {
            (raw.remaining.min(raw.limit), raw.resets_at - now)
        };
        Some(Self {
            resource,
            remaining,
            limit: raw.limit,
            seconds_until_reset,
        })
    }

    fn format_tooltip_line(self) -> String {
        let label = match self.resource {
            RateLimitResource::Search => "Search",
            RateLimitResource::GraphQl => "GraphQL",
            RateLimitResource::Core => "Core",
        };
        if self.seconds_until_reset > 0 {
            format!(
                "{label}: {}/{} left ({} until reset)",
                self.remaining,
                self.limit,
                format_countdown(self.seconds_until_reset)
            )
        } else {
            format!("{label}: {}/{} left", self.remaining, self.limit)
        }
    }
}

/// Formats every observed GitHub API budget for the Refresh button tooltip.
pub(super) fn format_usage_tooltip(usage: ApiUsageSnapshot, now: u64) -> Option<String> {
    let lines: Vec<String> = [
        usage
            .search
            .and_then(|limit| EffectiveBudget::of(RateLimitResource::Search, limit, now)),
        usage
            .graphql
            .and_then(|limit| EffectiveBudget::of(RateLimitResource::GraphQl, limit, now)),
        usage
            .core
            .and_then(|limit| EffectiveBudget::of(RateLimitResource::Core, limit, now)),
    ]
    .into_iter()
    .flatten()
    .map(EffectiveBudget::format_tooltip_line)
    .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// Formats a reset countdown concisely (`32s`, `4m 12s`, `42m`).
fn format_countdown(seconds: u64) -> String {
    if seconds < 60 {
        format!("{seconds}s")
    } else if seconds < 600 {
        let mins = seconds / 60;
        let secs = seconds % 60;
        if secs == 0 {
            format!("{mins}m")
        } else {
            format!("{mins}m {secs}s")
        }
    } else {
        format!("{}m", (seconds + 30) / 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limit(remaining: u32, limit: u32, resets_at: u64) -> RateLimit {
        RateLimit {
            limit,
            remaining,
            resets_at,
        }
    }

    #[test]
    fn formats_active_budgets_and_treats_expired_windows_as_refilled() {
        let usage = ApiUsageSnapshot {
            requests: 12,
            not_modified: 0,
            search: Some(limit(0, 30, 1_045)),
            graphql: Some(limit(4_900, 5_000, 1_252)),
            core: Some(limit(10, 5_000, 900)),
        };
        assert_eq!(
            format_usage_tooltip(usage, 1_000).as_deref(),
            Some(
                "Search: 0/30 left (45s until reset)\nGraphQL: 4900/5000 left (4m 12s until reset)\nCore: 5000/5000 left"
            )
        );
    }
}
