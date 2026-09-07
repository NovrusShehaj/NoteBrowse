//! Fuzzy matcher for quick open.
//!
//! Subsequence matching with the bonuses users expect: a match at a word or path
//! boundary beats one in the middle of a word, consecutive characters beat
//! scattered ones, and a match in the file name beats one in a parent folder.

/// A scored match with the byte ranges that matched, for highlighting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FuzzyMatch {
    pub score: i32,
    /// Char indices in the haystack that matched, ascending.
    pub positions: Vec<usize>,
}

const BONUS_BOUNDARY: i32 = 30;
const BONUS_CONSECUTIVE: i32 = 18;
const BONUS_CAMEL: i32 = 20;
const BONUS_EXACT_CASE: i32 = 4;
const BONUS_FILENAME: i32 = 25;
const PENALTY_GAP_START: i32 = -6;
const PENALTY_GAP_EXTEND: i32 = -2;

/// Score `needle` against `haystack`. Returns `None` when the needle is not a
/// subsequence of the haystack.
///
/// Greedy forward pass, then a backward "tightening" pass that pulls each match
/// as late as possible, which reproduces the intuitive result for paths like
/// `src/components/Button.tsx` matched against `button`.
pub fn match_score(needle: &str, haystack: &str) -> Option<FuzzyMatch> {
    if needle.is_empty() {
        return Some(FuzzyMatch {
            score: 0,
            positions: Vec::new(),
        });
    }
    let hay: Vec<char> = haystack.chars().collect();
    let need: Vec<char> = needle.chars().collect();
    if need.len() > hay.len() {
        return None;
    }

    // Forward pass: does it match at all?
    let mut fwd = Vec::with_capacity(need.len());
    let mut hi = 0usize;
    for &nc in &need {
        let target = nc.to_lowercase().next().unwrap_or(nc);
        let found = hay[hi..].iter().position(|hc| {
            hc.to_lowercase()
                .next()
                .map(|c| c == target)
                .unwrap_or(false)
        })?;
        fwd.push(hi + found);
        hi = hi + found + 1;
    }

    // Backward tightening: prefer the latest possible positions, which favours
    // the file name over parent directories.
    let mut positions = fwd.clone();
    let mut limit = hay.len();
    for i in (0..need.len()).rev() {
        let target = need[i].to_lowercase().next().unwrap_or(need[i]);
        let lower = if i == 0 { 0 } else { positions[i - 1] + 1 };
        let mut best = positions[i];
        for j in (lower..limit).rev() {
            if hay[j]
                .to_lowercase()
                .next()
                .map(|c| c == target)
                .unwrap_or(false)
            {
                best = j;
                break;
            }
        }
        positions[i] = best;
        limit = best;
    }

    // Where does the file name start? Matches after it score better.
    let name_start = haystack
        .rfind('/')
        .map(|i| haystack[..i].chars().count() + 1)
        .unwrap_or(0);

    let mut score = 0i32;
    let mut prev: Option<usize> = None;
    for (k, &pos) in positions.iter().enumerate() {
        let ch = hay[pos];
        if let Some(p) = prev {
            let gap = pos - p - 1;
            if gap == 0 {
                score += BONUS_CONSECUTIVE;
            } else {
                score += PENALTY_GAP_START + PENALTY_GAP_EXTEND * (gap.min(8) as i32 - 1);
            }
        }
        let at_boundary =
            pos == 0 || matches!(hay[pos - 1], '/' | '_' | '-' | ' ' | '.' | '(' | '[');
        if at_boundary {
            score += BONUS_BOUNDARY;
        } else if ch.is_uppercase() && hay[pos - 1].is_lowercase() {
            score += BONUS_CAMEL;
        }
        if pos >= name_start {
            score += BONUS_FILENAME;
        }
        if ch == need[k] {
            score += BONUS_EXACT_CASE;
        }
        prev = Some(pos);
    }

    // Shorter haystacks are better matches for the same needle.
    score -= (hay.len() as i32) / 12;
    // A prefix match on the file name is what people usually mean.
    if positions[0] == name_start {
        score += 20;
    }

    Some(FuzzyMatch { score, positions })
}
