import { useEffect, useMemo, useState } from "react";
import type { PinnedTag, TagCsvEntry, TagSearchResponse } from "../types";
import { TAG_GENRE_GROUPS } from "../tagGenres";
import { call, errorText } from "../utils";

const PAGE_SIZE = 100;

export function TagSearchModal({
  open,
  pinnedTags,
  defaultTags,
  onClose,
  onInsert,
  onPin,
}: {
  open: boolean;
  pinnedTags: PinnedTag[];
  defaultTags: string[];
  onClose: () => void;
  onInsert: (formattedTag: string) => void;
  onPin: (tag: string, label: string) => void;
}) {
  const [query, setQuery] = useState("");
  const [tierFilter, setTierFilter] = useState<number | "all">("all");
  const [activeGroupId, setActiveGroupId] = useState<string>(TAG_GENRE_GROUPS[0].id);
  const [selectedSubIds, setSelectedSubIds] = useState<string[]>([]);
  const [limit, setLimit] = useState(PAGE_SIZE);
  const [response, setResponse] = useState<TagSearchResponse | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [checkedTags, setCheckedTags] = useState<string[]>([]);
  const [pinDraft, setPinDraft] = useState<{ tag: string; label: string } | null>(null);
  const [customTag, setCustomTag] = useState("");
  const [customLabel, setCustomLabel] = useState("");

  const allSubgenres = useMemo(
    () =>
      TAG_GENRE_GROUPS.flatMap((group) =>
        group.subgenres.map((sub) => ({
          id: sub.id,
          groupId: group.id,
          groupLabel: group.label,
          label: sub.label,
          keywords: sub.keywords,
        })),
      ),
    [],
  );

  const genreGroupsPayload = useMemo(() => {
    const byGroup = new Map<string, string[]>();
    for (const subId of selectedSubIds) {
      const sub = allSubgenres.find((item) => item.id === subId);
      if (!sub) continue;
      const list = byGroup.get(sub.groupId) ?? [];
      list.push(...sub.keywords);
      byGroup.set(sub.groupId, list);
    }
    return Array.from(byGroup.entries()).map(([groupId, keywords]) => ({
      groupId,
      keywords: Array.from(new Set(keywords)),
    }));
  }, [selectedSubIds, allSubgenres]);

  useEffect(() => {
    if (!open) return;
    let active = true;
    const timer = window.setTimeout(() => {
      setLoading(true);
      setError("");
      void call<TagSearchResponse>("search_tags", {
        query,
        tiers: tierFilter === "all" ? [] : [tierFilter],
        genreGroups: genreGroupsPayload,
        subgenres: allSubgenres.map(({ id, groupId, keywords }) => ({ id, groupId, keywords })),
        limit,
        offset: 0,
      })
        .then((res) => {
          if (active) setResponse(res);
        })
        .catch((reason) => {
          if (active) setError(errorText(reason));
        })
        .finally(() => {
          if (active) setLoading(false);
        });
    }, 80);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [open, query, tierFilter, genreGroupsPayload, limit, allSubgenres]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  if (!open) return null;

  const activeGroup = TAG_GENRE_GROUPS.find((g) => g.id === activeGroupId) ?? TAG_GENRE_GROUPS[0];
  const pinnedSet = new Set([
    ...defaultTags.map((t) => t.toLowerCase()),
    ...pinnedTags.map((p) => p.tag.toLowerCase()),
  ]);

  function toggleSubgenre(subId: string) {
    setLimit(PAGE_SIZE);
    setSelectedSubIds((current) =>
      current.includes(subId) ? current.filter((id) => id !== subId) : [...current, subId],
    );
  }

  function clearFilters() {
    setQuery("");
    setTierFilter("all");
    setSelectedSubIds([]);
    setLimit(PAGE_SIZE);
  }

  function toggleChecked(tag: string) {
    setCheckedTags((current) =>
      current.includes(tag) ? current.filter((item) => item !== tag) : [...current, tag],
    );
  }

  function insertCombined() {
    if (!checkedTags.length) return;
    onInsert(`[${checkedTags.join(", ")}]`);
    setCheckedTags([]);
    onClose();
  }

  function handleCustomInsert(andPin: boolean) {
    const clean = customTag.trim().replace(/^\[|\]$/gu, "").trim();
    if (!clean) return;
    if (andPin) {
      onPin(clean, customLabel.trim() || clean);
    }
    onInsert(`[${clean}]`);
    setCustomTag("");
    setCustomLabel("");
    onClose();
  }

  function confirmPin(entry: TagCsvEntry) {
    const label = pinDraft?.tag === entry.tag ? pinDraft.label.trim() : entry.translated || entry.tag;
    onPin(entry.tag, label || entry.tag);
    setPinDraft(null);
  }

  const items = response?.items ?? [];
  const total = response?.total ?? 0;
  const counts = response?.subgenreCounts ?? {};

  return (
    <div className="tag-modal-backdrop" role="dialog" aria-modal="true" aria-label="全演技タグ検索">
      <div className="tag-modal">
        <header className="tag-modal-head">
          <div>
            <span className="section-label">Irodori-TTS v5 · TAG LIBRARY</span>
            <h2>全演技タグ検索（日本語訳つき）</h2>
          </div>
          <button type="button" className="icon-button" aria-label="閉じる" onClick={onClose}>
            ×
          </button>
        </header>

        <div className="tag-search-controls">
          <input
            type="text"
            value={query}
            onChange={(event) => {
              setQuery(event.target.value);
              setLimit(PAGE_SIZE);
            }}
            placeholder="日本語または英語で検索（例：ため息、くすくす、whisper、giggle）"
            autoFocus
          />
          <div className="tier-pills" role="group" aria-label="頻度ティア絞り込み">
            {(
              [
                ["all", "すべて"],
                [1, "Tier 1 (安定)"],
                [2, "Tier 2"],
                [3, "Tier 3"],
              ] as const
            ).map(([value, label]) => (
              <button
                key={String(value)}
                type="button"
                className={tierFilter === value ? "active" : ""}
                onClick={() => {
                  setTierFilter(value);
                  setLimit(PAGE_SIZE);
                }}
              >
                {label}
              </button>
            ))}
          </div>
          {(query || tierFilter !== "all" || selectedSubIds.length > 0) && (
            <button type="button" className="button subtle small" onClick={clearFilters}>
              クリア
            </button>
          )}
        </div>

        <div className="genre-browser">
          <div className="genre-group-tabs" role="tablist" aria-label="大ジャンル">
            {TAG_GENRE_GROUPS.map((group) => {
              const selectedCount = group.subgenres.filter((s) => selectedSubIds.includes(s.id)).length;
              return (
                <button
                  key={group.id}
                  type="button"
                  role="tab"
                  aria-selected={activeGroup.id === group.id}
                  className={activeGroup.id === group.id ? "active" : ""}
                  onClick={() => setActiveGroupId(group.id)}
                >
                  <span>{group.label}</span>
                  {selectedCount > 0 && <em className="genre-badge">{selectedCount}</em>}
                </button>
              );
            })}
          </div>
          <div className="subgenre-chips">
            {activeGroup.subgenres.map((sub) => {
              const selected = selectedSubIds.includes(sub.id);
              const count = counts[sub.id];
              return (
                <button
                  key={sub.id}
                  type="button"
                  className={`subgenre-chip ${selected ? "active" : ""}`}
                  onClick={() => toggleSubgenre(sub.id)}
                >
                  <span>{sub.label}</span>
                  {count !== undefined && <small className="mono">{count}</small>}
                </button>
              );
            })}
          </div>
          {selectedSubIds.length > 0 && (
            <div className="active-subgenres">
              <span className="muted">絞り込み中（別ジャンル同士はAND条件）:</span>
              {selectedSubIds.map((subId) => {
                const sub = allSubgenres.find((s) => s.id === subId);
                if (!sub) return null;
                return (
                  <button
                    key={sub.id}
                    type="button"
                    className="active-chip"
                    onClick={() => toggleSubgenre(sub.id)}
                  >
                    {sub.groupLabel}: {sub.label} ×
                  </button>
                );
              })}
            </div>
          )}
        </div>

        {checkedTags.length > 0 && (
          <div className="multi-insert-bar">
            <span className="mono">[{checkedTags.join(", ")}]</span>
            <div className="multi-insert-actions">
              <button type="button" className="button subtle small" onClick={() => setCheckedTags([])}>
                選択解除
              </button>
              <button type="button" className="button primary small" onClick={insertCombined}>
                まとめて挿入（{checkedTags.length}件）
              </button>
            </div>
          </div>
        )}

        <div className="tag-results-wrap">
          {error ? (
            <p className="inline-message">{error}</p>
          ) : loading && !items.length ? (
            <div className="loading-inline">タグを読み込んでいます…</div>
          ) : !items.length ? (
            <p className="results-empty">
              条件に一致するタグがありません。ジャンルや検索語を変えてみてください。
            </p>
          ) : (
            <div className="tag-results-grid">
              {items.map((entry) => {
                const isChecked = checkedTags.includes(entry.tag);
                const isPinned = pinnedSet.has(entry.tag.toLowerCase());
                const editingPin = pinDraft?.tag === entry.tag;
                return (
                  <div key={entry.tag} className={`tag-result-card ${isChecked ? "checked" : ""}`}>
                    <label className="tag-check" title="複数選択してカンマ連結">
                      <input
                        type="checkbox"
                        checked={isChecked}
                        onChange={() => toggleChecked(entry.tag)}
                      />
                    </label>
                    <button
                      type="button"
                      className="tag-insert-button"
                      title={`クリックして [${entry.tag}] を挿入`}
                      onClick={() => {
                        onInsert(`[${entry.tag}]`);
                        onClose();
                      }}
                    >
                      <span className="tag-ja">{entry.translated || entry.tag}</span>
                      <span className="tag-en mono">[{entry.tag}]</span>
                    </button>
                    <span className={`tier-badge tier-${entry.tier}`}>T{entry.tier}</span>
                    {editingPin ? (
                      <div className="pin-inline-form">
                        <input
                          type="text"
                          value={pinDraft.label}
                          onChange={(e) => setPinDraft({ tag: entry.tag, label: e.target.value })}
                          placeholder="ボタン名（日本語）"
                          onKeyDown={(e) => {
                            if (e.key === "Enter") confirmPin(entry);
                          }}
                        />
                        <button type="button" className="button primary small" onClick={() => confirmPin(entry)}>
                          保存
                        </button>
                      </div>
                    ) : (
                      <button
                        type="button"
                        className={`pin-button ${isPinned ? "pinned" : ""}`}
                        disabled={isPinned}
                        title={isPinned ? "パレットに登録済み" : "定番パレットにピン留め"}
                        onClick={() =>
                          setPinDraft({
                            tag: entry.tag,
                            label: entry.translated || entry.tag,
                          })
                        }
                      >
                        {isPinned ? "★" : "☆"}
                      </button>
                    )}
                  </div>
                );
              })}
            </div>
          )}
          {items.length < total && (
            <div className="tag-load-more">
              <button
                type="button"
                className="button subtle small"
                onClick={() => setLimit((current) => current + PAGE_SIZE)}
              >
                さらに{Math.min(PAGE_SIZE, total - items.length)}件を表示（残り {total - items.length} 件）
              </button>
            </div>
          )}
        </div>

        <footer className="tag-modal-foot">
          <span className="muted mono">
            一致: {total.toLocaleString("ja-JP")}件 · 表示中: {items.length.toLocaleString("ja-JP")}件
          </span>
          <div className="custom-tag-row">
            <input
              type="text"
              value={customTag}
              onChange={(e) => setCustomTag(e.target.value)}
              placeholder="自由記述タグ（英語）例: soft breathy giggle"
            />
            <input
              type="text"
              value={customLabel}
              onChange={(e) => setCustomLabel(e.target.value)}
              placeholder="パレット名（任意）"
            />
            <button
              type="button"
              className="button subtle small"
              disabled={!customTag.trim()}
              onClick={() => handleCustomInsert(false)}
            >
              そのまま挿入
            </button>
            <button
              type="button"
              className="button primary small"
              disabled={!customTag.trim()}
              onClick={() => handleCustomInsert(true)}
            >
              ★ 追加して挿入
            </button>
          </div>
        </footer>
      </div>
    </div>
  );
}
