//! Site permissions for camera, microphone and location (FR-SEC-02, FR-SEC-03): which key a
//! decision is stored under, and what happens to a request.

/// A stored choice. `Ask` means nothing is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Ask,
    Allow,
    Block,
}

/// What to do with a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Grant,
    Deny,
    Prompt,
}

/// A site asking for itself is stored under its origin. A site embedded in another one is stored
/// under the pair, so allowing it on one page does not allow it on every page that embeds it.
pub fn key(requester: &str, top: &str) -> String {
    if requester == top {
        requester.to_owned()
    } else {
        format!("{requester}^{top}")
    }
}

/// The choice that applies in a private window: its own answers first, then blocks (never
/// allows) from normal windows.
pub fn private_choice(private: Choice, normal: Choice) -> Choice {
    match (private, normal) {
        (Choice::Ask, Choice::Block) => Choice::Block,
        (Choice::Ask, _) => Choice::Ask,
        (own, _) => own,
    }
}

/// One verdict for everything a request asks for (camera and microphone arrive together).
pub fn verdict(choices: &[Choice]) -> Verdict {
    if choices.contains(&Choice::Block) {
        Verdict::Deny
    } else if !choices.is_empty() && choices.iter().all(|c| *c == Choice::Allow) {
        Verdict::Grant
    } else {
        Verdict::Prompt
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_sites_are_keyed_by_the_pair() {
        assert_eq!(
            key("https://a.example", "https://a.example"),
            "https://a.example"
        );
        assert_eq!(
            key("https://video.example", "https://news.example"),
            "https://video.example^https://news.example"
        );
    }

    #[test]
    fn a_block_wins_and_a_new_kind_prompts() {
        use Choice::{Allow, Ask, Block};
        assert_eq!(verdict(&[Allow]), Verdict::Grant);
        assert_eq!(verdict(&[Allow, Allow]), Verdict::Grant);
        assert_eq!(verdict(&[Allow, Ask]), Verdict::Prompt);
        assert_eq!(verdict(&[Ask, Block]), Verdict::Deny);
        assert_eq!(verdict(&[]), Verdict::Prompt);
    }

    #[test]
    fn private_windows_inherit_blocks_only() {
        use Choice::{Allow, Ask, Block};
        assert_eq!(private_choice(Ask, Allow), Ask);
        assert_eq!(private_choice(Ask, Block), Block);
        assert_eq!(private_choice(Allow, Block), Allow);
        assert_eq!(private_choice(Block, Allow), Block);
    }
}
