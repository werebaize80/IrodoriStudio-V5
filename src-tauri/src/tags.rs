use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

const BUNDLED_TAGS_CSV: &str = include_str!("../resources/tags_translated.csv");

#[derive(Debug, Clone)]
struct TagRecord {
    tag: String,
    tier: u8,
    translated: String,
    tag_lower: String,
    translated_lower: String,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TagItem {
    pub tag: String,
    pub tier: u8,
    pub translated: String,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SubgenreFilter {
    pub id: String,
    pub group_id: String,
    pub keywords: Vec<String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct GenreFilterGroup {
    pub group_id: String,
    pub keywords: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagSearchResponse {
    pub total: usize,
    pub items: Vec<TagItem>,
    pub subgenre_counts: HashMap<String, usize>,
    pub source: String,
}

static BUNDLED_RECORDS: OnceLock<Vec<TagRecord>> = OnceLock::new();

fn unquote_csv_field(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        trimmed[1..trimmed.len() - 1].replace("\"\"", "\"")
    } else {
        trimmed.to_string()
    }
}

fn parse_translated_csv(csv_text: &str) -> Vec<TagRecord> {
    let mut records = Vec::new();
    for (index, line) in csv_text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || (index == 0 && trimmed.starts_with("tag,")) {
            continue;
        }
        let Some((tag_part, rest)) = trimmed.split_once(',') else {
            continue;
        };
        let (tier_part, translated_part) = match rest.split_once(',') {
            Some((tier, translated)) => (tier, translated),
            None => (rest, ""),
        };
        let tag = unquote_csv_field(tag_part);
        if tag.is_empty() {
            continue;
        }
        let tier = tier_part.trim().parse::<u8>().unwrap_or(3).clamp(1, 3);
        let translated = unquote_csv_field(translated_part);
        records.push(TagRecord {
            tag_lower: tag.to_ascii_lowercase(),
            translated_lower: translated.to_lowercase(),
            tag,
            tier,
            translated,
        });
    }
    records
}

fn parse_upstream_tags_csv(csv_text: &str) -> Vec<(String, u8)> {
    let mut rows = Vec::new();
    for (index, line) in csv_text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || (index == 0 && trimmed.starts_with("tag,")) {
            continue;
        }
        let Some((tag_part, tier_part)) = trimmed.split_once(',') else {
            continue;
        };
        let tag = unquote_csv_field(tag_part);
        if tag.is_empty() {
            continue;
        }
        let tier = tier_part.trim().parse::<u8>().unwrap_or(3).clamp(1, 3);
        rows.push((tag, tier));
    }
    rows
}

fn load_records(irodori_root: Option<&Path>) -> (Vec<TagRecord>, String) {
    let bundled = BUNDLED_RECORDS.get_or_init(|| parse_translated_csv(BUNDLED_TAGS_CSV));
    let Some(upstream_path) = irodori_root.map(|root| root.join("docs").join("tags.csv")) else {
        return (bundled.clone(), "bundled".to_string());
    };
    let Ok(upstream_text) = fs::read_to_string(&upstream_path) else {
        return (bundled.clone(), "bundled".to_string());
    };
    let mut records = bundled.clone();
    let mut seen: HashSet<String> = records.iter().map(|r| r.tag_lower.clone()).collect();
    let mut added = 0_usize;
    for (tag, tier) in parse_upstream_tags_csv(&upstream_text) {
        let tag_lower = tag.to_ascii_lowercase();
        if seen.insert(tag_lower.clone()) {
            records.push(TagRecord {
                tag_lower,
                translated_lower: String::new(),
                tag,
                tier,
                translated: String::new(),
            });
            added += 1;
        }
    }
    let source = if added > 0 {
        format!("bundled+upstream(+{added})")
    } else {
        "bundled+upstream".to_string()
    };
    (records, source)
}

fn matches_keyword(record: &TagRecord, keyword_lower: &str) -> bool {
    record.tag_lower.contains(keyword_lower) || record.translated_lower.contains(keyword_lower)
}

fn matches_query(record: &TagRecord, query_tokens: &[String]) -> bool {
    query_tokens
        .iter()
        .all(|token| matches_keyword(record, token))
}

fn matches_genre_group(record: &TagRecord, keywords_lower: &[String]) -> bool {
    if keywords_lower.is_empty() {
        return true;
    }
    keywords_lower
        .iter()
        .any(|keyword| matches_keyword(record, keyword))
}

fn search_records(
    records: &[TagRecord],
    source: String,
    query: &str,
    tiers: &[u8],
    genre_groups: &[GenreFilterGroup],
    subgenres: &[SubgenreFilter],
    limit: usize,
    offset: usize,
) -> TagSearchResponse {
    let query_tokens: Vec<String> = query
        .split_whitespace()
        .map(|token| token.trim().to_lowercase())
        .filter(|token| !token.is_empty())
        .collect();
    let normalized_groups: Vec<(String, Vec<String>)> = genre_groups
        .iter()
        .map(|group| {
            let keywords = group
                .keywords
                .iter()
                .map(|kw| kw.trim().to_lowercase())
                .filter(|kw| !kw.is_empty())
                .collect::<Vec<_>>();
            (group.group_id.clone(), keywords)
        })
        .filter(|(_, keywords)| !keywords.is_empty())
        .collect();

    let tier_allowed = |tier: u8| tiers.is_empty() || tiers.contains(&tier);

    // Base matches (query + tier) used for subgenre live counts combined with OTHER active groups.
    let base_matches: Vec<&TagRecord> = records
        .iter()
        .filter(|record| tier_allowed(record.tier) && matches_query(record, &query_tokens))
        .collect();

    let mut subgenre_counts = HashMap::with_capacity(subgenres.len());
    for sub in subgenres {
        let sub_keywords: Vec<String> = sub
            .keywords
            .iter()
            .map(|kw| kw.trim().to_lowercase())
            .filter(|kw| !kw.is_empty())
            .collect();
        let count = base_matches
            .iter()
            .filter(|record| {
                normalized_groups
                    .iter()
                    .filter(|(gid, _)| gid != &sub.group_id)
                    .all(|(_, kws)| matches_genre_group(record, kws))
                    && matches_genre_group(record, &sub_keywords)
            })
            .count();
        subgenre_counts.insert(sub.id.clone(), count);
    }

    let mut filtered: Vec<&TagRecord> = base_matches
        .into_iter()
        .filter(|record| {
            normalized_groups
                .iter()
                .all(|(_, kws)| matches_genre_group(record, kws))
        })
        .collect();

    let full_query = query.trim().to_lowercase();
    filtered.sort_by(|left, right| {
        let left_exact = !full_query.is_empty()
            && (left.tag_lower == full_query || left.translated_lower == full_query);
        let right_exact = !full_query.is_empty()
            && (right.tag_lower == full_query || right.translated_lower == full_query);
        right_exact
            .cmp(&left_exact)
            .then_with(|| left.tier.cmp(&right.tier))
            .then_with(|| left.tag_lower.cmp(&right.tag_lower))
    });

    let total = filtered.len();
    let items = filtered
        .into_iter()
        .skip(offset)
        .take(limit.clamp(1, 500))
        .map(|record| TagItem {
            tag: record.tag.clone(),
            tier: record.tier,
            translated: record.translated.clone(),
        })
        .collect();

    TagSearchResponse {
        total,
        items,
        subgenre_counts,
        source,
    }
}

#[tauri::command(rename_all = "camelCase")]
pub fn search_tags(
    query: String,
    tiers: Vec<u8>,
    genre_groups: Vec<GenreFilterGroup>,
    subgenres: Vec<SubgenreFilter>,
    limit: Option<usize>,
    offset: Option<usize>,
) -> Result<TagSearchResponse, String> {
    let irodori_root = crate::portable_paths()
        .ok()
        .and_then(|paths| crate::read_tts_config(&paths).ok())
        .map(|config| std::path::PathBuf::from(config.irodori_root));
    let (records, source) = load_records(irodori_root.as_deref());
    Ok(search_records(
        &records,
        source,
        &query,
        &tiers,
        &genre_groups,
        &subgenres,
        limit.unwrap_or(100),
        offset.unwrap_or(0),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bundled_translated_csv() {
        let records = parse_translated_csv(BUNDLED_TAGS_CSV);
        assert!(records.len() > 17_000);
        let first = records.iter().find(|r| r.tag == "accusatory").expect("accusatory");
        assert_eq!(first.tier, 1);
        assert!(!first.translated.is_empty());
    }

    #[test]
    fn sorts_by_tier_and_filters_by_genre_and_japanese_query() {
        let sample = "\
tag,tier,translated
soft breathy giggle,1,柔らかい息混じりの含み笑い
loud laugh,2,大きな笑い声
whispered sigh,1,囁くようなため息
angry shout,3,怒りの叫び
";
        let records = parse_translated_csv(sample);
        let res = search_records(
            &records,
            "test".to_string(),
            "笑い",
            &[],
            &[],
            &[],
            50,
            0,
        );
        assert_eq!(res.total, 2);
        assert_eq!(res.items[0].tag, "soft breathy giggle");
        assert_eq!(res.items[1].tag, "loud laugh");

        let and_res = search_records(
            &records,
            "test".to_string(),
            "",
            &[],
            &[
                GenreFilterGroup {
                    group_id: "laugh".to_string(),
                    keywords: vec!["giggle".to_string(), "laugh".to_string()],
                },
                GenreFilterGroup {
                    group_id: "tone".to_string(),
                    keywords: vec!["soft".to_string(), "whisper".to_string()],
                },
            ],
            &[],
            50,
            0,
        );
        assert_eq!(and_res.total, 1);
        assert_eq!(and_res.items[0].tag, "soft breathy giggle");
    }
}
