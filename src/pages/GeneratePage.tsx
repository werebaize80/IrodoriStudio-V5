import {
  type Dispatch,
  type PointerEvent as ReactPointerEvent,
  type SetStateAction,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import type {
  ContinuationSource,
  FreeTagItem,
  Generation,
  Notice,
  PinnedTag,
  ScopedTag,
  Segment,
  SplitMode,
  TagPalettePrefs,
  TtsConfig,
  TtsStatus,
  Voice,
} from "../types";
import { PRESETS, SCOPED_TAGS, STYLE_PRESETS } from "../constants";
import {
  analyzeText,
  buildFreeTagItems,
  call,
  errorText,
  explainError,
  moveTagInOrder,
  normalizeTagOrder,
  nowLabel,
  readDraftStyle,
  readDraftText,
  sameTagOrder,
  saveDraftStyle,
  saveDraftText,
  segmentIndexAt,
  serviceState,
} from "../utils";
import { VoiceAvatar } from "../components/common";
import { WavePlayer } from "../components/WavePlayer";
import { TagSearchModal } from "../components/TagSearchModal";

export function FreeTagPalette({
  pinnedTags,
  savedOrder,
  onOrderChange,
  onUnpin,
  onInsert,
  onOpenSearch,
  onNotice,
}: {
  pinnedTags: PinnedTag[];
  savedOrder: string[];
  onOrderChange: (order: string[]) => Promise<void>;
  onUnpin: (tag: string) => Promise<void>;
  onInsert: (formattedTag: string) => void;
  onOpenSearch: () => void;
  onNotice: (notice: Notice) => void;
}) {
  const [reorderMode, setReorderMode] = useState(false);
  const [previewOrder, setPreviewOrder] = useState<string[] | null>(null);
  const [draggingTag, setDraggingTag] = useState<string | null>(null);
  const dragRef = useRef<{
    tag: string;
    baseOrder: string[];
    previewOrder: string[];
    pointerId: number;
    cleanup: () => void;
  } | null>(null);

  const allItems = useMemo(() => buildFreeTagItems(pinnedTags), [pinnedTags]);

  function endDrag(commit: boolean) {
    const drag = dragRef.current;
    if (!drag) return;
    drag.cleanup();
    dragRef.current = null;
    setDraggingTag(null);
    setPreviewOrder(null);
    if (!commit || sameTagOrder(drag.baseOrder, drag.previewOrder)) return;
    const next = drag.previewOrder;
    void onOrderChange(next).catch(() => {
      onNotice({
        kind: "warning",
        title: "並び順を保存できませんでした",
        body: "保存先を確認して、もう一度並べ替えてください。",
      });
    });
  }

  useEffect(() => {
    if (!reorderMode) endDrag(false);
  }, [reorderMode]);

  useEffect(
    () => () => {
      const drag = dragRef.current;
      drag?.cleanup();
      dragRef.current = null;
    },
    [],
  );

  const orderedTags = useMemo(() => {
    const order = normalizeTagOrder(previewOrder ?? savedOrder, allItems);
    const itemsMap = new Map(allItems.map((item) => [item.tag, item]));
    return order
      .map((tag) => itemsMap.get(tag))
      .filter((item): item is FreeTagItem => Boolean(item));
  }, [previewOrder, savedOrder, allItems]);

  function previewAt(clientX: number, clientY: number) {
    const drag = dragRef.current;
    if (!drag) return;
    const target = document
      .elementFromPoint(clientX, clientY)
      ?.closest<HTMLElement>("[data-tag-palette-item]");
    const targetTag = target?.dataset.tag;
    let next = drag.previewOrder;
    if (targetTag && targetTag !== drag.tag) {
      const rect = target.getBoundingClientRect();
      next = moveTagInOrder(
        drag.baseOrder,
        drag.tag,
        targetTag,
        clientX >= rect.left + rect.width / 2,
      );
    }
    if (!sameTagOrder(next, drag.previewOrder)) {
      drag.previewOrder = next;
      setPreviewOrder(next);
    }
  }

  function startDrag(event: ReactPointerEvent<HTMLSpanElement>, tag: string) {
    if (!reorderMode) return;
    event.preventDefault();
    event.stopPropagation();
    endDrag(false);
    const baseOrder = normalizeTagOrder(savedOrder, allItems);
    const pointerId = event.pointerId;
    const onMove = (moveEvent: PointerEvent) => {
      if (moveEvent.pointerId !== pointerId) return;
      moveEvent.preventDefault();
      previewAt(moveEvent.clientX, moveEvent.clientY);
    };
    const onUp = (upEvent: PointerEvent) => {
      if (upEvent.pointerId !== pointerId) return;
      upEvent.preventDefault();
      previewAt(upEvent.clientX, upEvent.clientY);
      endDrag(true);
    };
    const onCancel = (cancelEvent: PointerEvent) => {
      if (cancelEvent.pointerId !== pointerId) return;
      endDrag(false);
    };
    const cleanup = () => {
      window.removeEventListener("pointermove", onMove, true);
      window.removeEventListener("pointerup", onUp, true);
      window.removeEventListener("pointercancel", onCancel, true);
    };
    dragRef.current = { tag, baseOrder, previewOrder: baseOrder, pointerId, cleanup };
    window.addEventListener("pointermove", onMove, true);
    window.addEventListener("pointerup", onUp, true);
    window.addEventListener("pointercancel", onCancel, true);
    setDraggingTag(tag);
    setPreviewOrder(baseOrder);
  }

  return (
    <div className={`palette emoji-palette ${reorderMode ? "reorder-mode" : ""}`}>
      <div className="emoji-palette-toolbar">
        <span className="palette-label">演技タグを挿入（自由形式 [...]）</span>
        <div className="palette-toolbar-actions">
          <button type="button" className="button subtle small" onClick={onOpenSearch}>
            🔍 全タグ検索
          </button>
          <button
            type="button"
            className={`emoji-reorder-toggle ${reorderMode ? "on" : ""}`}
            aria-pressed={reorderMode}
            onClick={() => setReorderMode((current) => !current)}
          >
            <span>並べ替え</span>
            <i />
          </button>
        </div>
      </div>
      {orderedTags.map((item) => (
        <div
          key={item.tag}
          className={`palette-item-wrap ${draggingTag === item.tag ? "dragging" : ""}`}
          data-tag-palette-item="true"
          data-tag={item.tag}
        >
          <button
            type="button"
            className={`palette-item ${item.pinned ? "pinned" : ""}`}
            title={`${item.label}：[${item.tag}]（${item.description}）`}
            onClick={() => {
              if (!reorderMode) onInsert(`[${item.tag}]`);
            }}
          >
            <span className="tag-bullet">{item.pinned ? "★" : "●"}</span>
            <b>{item.label}</b>
            {reorderMode && (
              <span
                className="palette-drag-handle"
                role="button"
                aria-label={`${item.label}をドラッグして移動`}
                onClick={(event) => event.stopPropagation()}
                onPointerDown={(event) => startDrag(event, item.tag)}
              >
                ⠿
              </span>
            )}
          </button>
          {reorderMode && item.pinned && (
            <button
              type="button"
              className="palette-unpin"
              title="ピン留めを解除"
              onClick={() => void onUnpin(item.tag)}
            >
              ×
            </button>
          )}
        </div>
      ))}
    </div>
  );
}

type DetailOverrides = {
  seed: string;
  numSteps: string;
  cfgScaleText: string;
  cfgScaleSpeaker: string;
  cfgScaleVoice: string;
  cfgScaleStyle: string;
  cfgScaleTag: string;
};

const EMPTY_DETAIL: DetailOverrides = {
  seed: "",
  numSteps: "",
  cfgScaleText: "",
  cfgScaleSpeaker: "",
  cfgScaleVoice: "",
  cfgScaleStyle: "",
  cfgScaleTag: "",
};

function parseOptionalNumber(raw: string): number | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const num = Number(trimmed);
  return Number.isFinite(num) ? num : null;
}

export function GeneratePage({
  voices,
  ttsStatus = null,
  generations,
  setGenerations,
  onNotice,
}: {
  voices: Voice[];
  ttsStatus?: TtsStatus | null;
  generations: Generation[];
  setGenerations: Dispatch<SetStateAction<Generation[]>>;
  onNotice: (notice: Notice) => void;
}) {
  const [text, setText] = useState(readDraftText);
  const [splitMode, setSplitMode] = useState<SplitMode>("blank-line");
  const [segments, setSegments] = useState<Segment[]>(() => analyzeText(readDraftText(), "blank-line"));
  const [selectedSegment, setSelectedSegment] = useState(0);
  const [voiceId, setVoiceId] = useState(voices[0]?.id ?? "none");
  const [styleCaption, setStyleCaption] = useState(readDraftStyle);
  const [preset, setPreset] = useState("standard");
  const [chainContinuation, setChainContinuation] = useState(false);
  const [continuationSource, setContinuationSource] = useState<ContinuationSource | null>(null);
  const [detailOpen, setDetailOpen] = useState(false);
  const [detail, setDetail] = useState<DetailOverrides>(EMPTY_DETAIL);
  const [configDefaults, setConfigDefaults] = useState<TtsConfig | null>(null);
  const [tagOrder, setTagOrder] = useState<string[]>([]);
  const [pinnedTags, setPinnedTags] = useState<PinnedTag[]>([]);
  const [tagSearchOpen, setTagSearchOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [stopRequested, setStopRequested] = useState(false);
  const [activeIndex, setActiveIndex] = useState<number | null>(null);
  const [doneCount, setDoneCount] = useState(0);
  const stopRef = useRef(false);
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);

  useEffect(() => {
    if (voices.length && !voices.some((voice) => voice.id === voiceId)) setVoiceId(voices[0].id);
  }, [voices, voiceId]);

  useEffect(() => {
    void (async () => {
      try {
        const [config, prefs] = await Promise.all([
          call<TtsConfig>("get_tts_config"),
          call<TagPalettePrefs>("get_tag_palette_prefs"),
        ]);
        setConfigDefaults(config);
        const mode: SplitMode = config.splitMode === "newline" ? "newline" : "blank-line";
        setSplitMode(mode);
        setSegments(analyzeText(text, mode));
        setTagOrder(prefs.order ?? []);
        setPinnedTags(prefs.pinnedTags ?? []);
      } catch {
        /* 開発ブラウザでは既定値を使用 */
      }
    })();
  }, []);

  const selectedVoice = voices.find((voice) => voice.id === voiceId);

  function updateText(value: string, mode: SplitMode = splitMode) {
    setText(value);
    saveDraftText(value);
    setSegments(analyzeText(value, mode));
    setSelectedSegment(0);
  }

  function updateStyle(value: string) {
    setStyleCaption(value);
    saveDraftStyle(value);
  }

  async function toggleSplitMode() {
    const next: SplitMode = splitMode === "blank-line" ? "newline" : "blank-line";
    setSplitMode(next);
    setSegments(analyzeText(text, next));
    setSelectedSegment(0);
    try {
      await call("save_split_mode", { splitMode: next });
    } catch {
      /* ignore in browser */
    }
  }

  function insertScopedTag(scoped: ScopedTag) {
    const textarea = textareaRef.current;
    const start = textarea?.selectionStart ?? text.length;
    const end = textarea?.selectionEnd ?? start;
    const open = `<${scoped.tag}>`;
    const close = `</${scoped.tag}>`;
    const selected = text.slice(start, end);
    const inserted = `${open}${selected}${close}`;
    const nextText = `${text.slice(0, start)}${inserted}${text.slice(end)}`;
    updateText(nextText);
    const cursorPos = selected ? start + inserted.length : start + open.length;
    setSelectedSegment(segmentIndexAt(nextText, cursorPos, splitMode));
    window.requestAnimationFrame(() => {
      textarea?.focus();
      textarea?.setSelectionRange(cursorPos, cursorPos);
    });
  }

  function insertFreeTag(formattedTag: string) {
    const textarea = textareaRef.current;
    const start = textarea?.selectionStart ?? text.length;
    const end = textarea?.selectionEnd ?? start;
    const nextText = `${text.slice(0, start)}${formattedTag}${text.slice(end)}`;
    updateText(nextText);
    const position = start + formattedTag.length;
    setSelectedSegment(segmentIndexAt(nextText, position, splitMode));
    window.requestAnimationFrame(() => {
      textarea?.focus();
      textarea?.setSelectionRange(position, position);
    });
  }

  async function persistTagPrefs(nextOrder: string[], nextPinned: PinnedTag[]) {
    setTagOrder(nextOrder);
    setPinnedTags(nextPinned);
    try {
      await call("save_tag_palette_prefs", { order: nextOrder, pinnedTags: nextPinned });
    } catch {
      /* ignore in dev browser */
    }
  }

  async function pinTag(tag: string, label: string) {
    if (pinnedTags.some((p) => p.tag.toLowerCase() === tag.toLowerCase())) return;
    const nextPinned: PinnedTag[] = [
      ...pinnedTags,
      { id: `pin-${Date.now()}`, label: label.trim() || tag, tag },
    ];
    const nextOrder = tagOrder.includes(tag) ? tagOrder : [...tagOrder, tag];
    await persistTagPrefs(nextOrder, nextPinned);
    onNotice({
      kind: "success",
      title: "パレットに追加しました",
      body: `「${label.trim() || tag}」を定番パレットにピン留めしました。`,
    });
  }

  async function unpinTag(tag: string) {
    const nextPinned = pinnedTags.filter((p) => p.tag !== tag);
    const nextOrder = tagOrder.filter((t) => t !== tag);
    await persistTagPrefs(nextOrder, nextPinned);
  }

  async function generateOne(
    sourceText: string,
    options?: {
      voiceIdOverride?: string | null;
      styleOverride?: string;
      presetOverride?: string;
      seedOverride?: number | null;
      continuation?: ContinuationSource | null;
    },
  ) {
    const seedVal =
      options?.seedOverride !== undefined
        ? options.seedOverride
        : parseOptionalNumber(detail.seed);
    const numStepsVal = parseOptionalNumber(detail.numSteps);
    const cfgText = parseOptionalNumber(detail.cfgScaleText);
    const cfgSpeaker = parseOptionalNumber(detail.cfgScaleSpeaker);
    const cfgVoice = parseOptionalNumber(detail.cfgScaleVoice);
    const cfgStyle = parseOptionalNumber(detail.cfgScaleStyle);
    const cfgTag = parseOptionalNumber(detail.cfgScaleTag);

    return call<Generation>("generate_speech", {
      request: {
        text: sourceText,
        voiceId: options?.voiceIdOverride !== undefined ? options.voiceIdOverride : voiceId || null,
        styleCaption: options?.styleOverride ?? styleCaption,
        preset: options?.presetOverride ?? preset,
        seedOverride: seedVal != null ? Math.trunc(seedVal) : null,
        numStepsOverride: numStepsVal != null ? Math.max(1, Math.trunc(numStepsVal)) : null,
        cfgScaleText: cfgText,
        cfgScaleSpeaker: cfgSpeaker,
        cfgScaleVoice: cfgVoice,
        cfgScaleStyle: cfgStyle,
        cfgScaleTag: cfgTag,
        continuationWav: options?.continuation?.audioPath ?? null,
        originalText: options?.continuation?.text ?? null,
      },
    });
  }

  function ensureServerReady(): boolean {
    if (ttsStatus?.healthy) return true;
    onNotice({
      kind: "warning",
      title: "サーバーの準備が完了していません",
      body: ttsStatus?.running
        ? "サーバーと音声モデルの準備が終わるまで待ってください。"
        : "右上の↻ボタンまたは「▶ サーバーを起動」からサーバーを起動してください。",
      detail: ttsStatus?.message ?? "サーバーの状態を確認しています。",
    });
    return false;
  }

  async function generateSingleSegment(index: number) {
    if (busy || !ensureServerReady()) return;
    const item = segments[index];
    if (!item || !item.text.trim()) {
      return onNotice({
        kind: "warning",
        title: "文章が空です",
        body: "生成する区間に文章を入力してください。",
      });
    }
    setBusy(true);
    setStopRequested(false);
    setActiveIndex(index);
    setDoneCount(0);
    stopRef.current = false;
    try {
      const generation = await generateOne(item.text, { continuation: continuationSource });
      setGenerations((current) => [generation, ...current]);
      setDoneCount(1);
      onNotice({
        kind: "success",
        title: `区間 ${index + 1} を生成しました`,
        body: "生成結果に追加しました。",
      });
    } catch (error) {
      onNotice({
        kind: "error",
        title: "音声を生成できませんでした",
        body: explainError(errorText(error)),
        detail: errorText(error),
      });
    } finally {
      setBusy(false);
      setActiveIndex(null);
    }
  }

  async function generateAll() {
    if (!ensureServerReady()) return;
    const items = segments.length ? segments : analyzeText(text, splitMode);
    if (!items.some((item) => item.text.trim()))
      return onNotice({
        kind: "warning",
        title: "文章が入力されていません",
        body: "音声に変換する文章を入力してください。",
      });
    setBusy(true);
    setStopRequested(false);
    setDoneCount(0);
    stopRef.current = false;
    let currentContinuation: ContinuationSource | null = continuationSource;
    try {
      for (const [index, item] of items.entries()) {
        if (stopRef.current) break;
        setActiveIndex(index);
        const generation = await generateOne(item.text, { continuation: currentContinuation });
        setGenerations((current) => [generation, ...current]);
        setDoneCount(index + 1);
        if (chainContinuation) {
          currentContinuation = {
            audioPath: generation.audioPath,
            text: generation.text,
            label: `区間 ${index + 1}`,
          };
        }
      }
      if (!stopRef.current)
        onNotice({
          kind: "success",
          title: "音声を生成しました",
          body: "生成結果に追加しました。残したい音声は星のボタンでお気に入りに保存してください。",
        });
    } catch (error) {
      onNotice({
        kind: "error",
        title: "音声を生成できませんでした",
        body: explainError(errorText(error)),
        detail: errorText(error),
      });
    } finally {
      setBusy(false);
      setActiveIndex(null);
    }
  }

  async function retakeGeneration(item: Generation) {
    if (busy || !ensureServerReady()) return;
    setBusy(true);
    setStopRequested(false);
    setActiveIndex(null);
    try {
      const generation = await generateOne(item.text, {
        voiceIdOverride: item.voiceId,
        styleOverride: item.styleCaption,
        presetOverride: item.preset,
        seedOverride: parseOptionalNumber(detail.seed),
        continuation: null,
      });
      setGenerations((current) => [generation, ...current]);
      onNotice({
        kind: "success",
        title: "リテイクを生成しました",
        body: "同じ文章・演技条件で新しく生成しました。",
      });
    } catch (error) {
      onNotice({
        kind: "error",
        title: "リテイクできませんでした",
        body: explainError(errorText(error)),
        detail: errorText(error),
      });
    } finally {
      setBusy(false);
    }
  }

  function restoreConditions(item: Generation) {
    updateText(item.text);
    if (item.voiceId && voices.some((v) => v.id === item.voiceId)) {
      setVoiceId(item.voiceId);
    }
    updateStyle(item.styleCaption);
    if (PRESETS.some((p) => p.id === item.preset)) {
      setPreset(item.preset);
    }
    onNotice({
      kind: "success",
      title: "条件を台本へ戻しました",
      body: "文章・ボイス・演技指示を現在の入力欄に復元しました。",
    });
  }

  function stopGeneration() {
    stopRef.current = true;
    setStopRequested(true);
  }

  async function favorite(item: Generation) {
    try {
      const updated = await call<Generation>("favorite_generation", { generationId: item.id });
      setGenerations((current) =>
        current.map((entry) =>
          entry.id === item.id ? { ...entry, isFavorite: true, audioPath: updated.audioPath } : entry,
        ),
      );
      onNotice({
        kind: "success",
        title: "お気に入りに保存しました",
        body: "音声をお気に入りフォルダに保存しました。",
      });
    } catch (error) {
      onNotice({
        kind: "error",
        title: "保存できませんでした",
        body: "お気に入りへの保存に失敗しました。",
        detail: errorText(error),
      });
    }
  }

  const serverState = serviceState(ttsStatus);
  const ready = Boolean(ttsStatus?.healthy);
  const trackStatus = (index: number) =>
    busy && activeIndex === index
      ? "生成中"
      : index < doneCount
        ? "完了"
        : stopRequested && !busy
          ? "停止"
          : "待機";

  return (
    <section className="generate-page studio">
      <div className="studio-main">
        <section className="deck composer-deck">
          <header className="deck-head">
            <span className="deck-index">01</span>
            <h2>台本</h2>
            <span className="deck-note">
              {splitMode === "blank-line"
                ? "空行（2回改行）ごとに1区間 · 1回最大60秒まで生成"
                : "改行ごとに1区間として生成"}
            </span>
            <div className="deck-tools">
              <button
                type="button"
                className="split-mode-toggle"
                onClick={() => void toggleSplitMode()}
                title="台本の区間分割ルールを切り替えます"
              >
                {splitMode === "blank-line" ? "区切り: 空行（標準）" : "区切り: 改行"}
              </button>
              <span className="mono">{text.length.toLocaleString("ja-JP")}字</span>
              <button type="button" className="text-button" onClick={() => updateText("")}>
                クリア
              </button>
            </div>
          </header>
          <div className="scoped-tag-bar" role="toolbar" aria-label="範囲タグを挿入">
            <span className="scoped-tag-label">範囲タグ</span>
            {SCOPED_TAGS.map((scoped) => (
              <button
                key={scoped.id}
                type="button"
                className="scoped-tag-button"
                title={scoped.description}
                onClick={() => insertScopedTag(scoped)}
              >
                {scoped.label}
              </button>
            ))}
          </div>
          <textarea
            ref={textareaRef}
            value={text}
            onChange={(event) => updateText(event.target.value)}
            placeholder="ここに文章を入力してください。文字を選択して上の範囲タグを押すと <whisper>...</whisper> で囲めます。"
            aria-label="話してほしい文章"
          />
          <p className="composer-hint">
            v5では1区間最大60秒まで連続生成できます。長く続ける場合は空行で区切るか「継続生成」をお試しください。
          </p>
        </section>

        <section className="deck track-deck">
          <header className="deck-head">
            <span className="deck-index">02</span>
            <h2>生成リスト</h2>
            <span className="deck-note">
              {segments.length}区間 · 自由形式タグはカーソル位置に入ります
            </span>
            <div className="deck-tools">
              <label className="chain-toggle" title="ONにすると前の区間の音声・テキストを次の区間の継続元として自動引き継ぎします">
                <input
                  type="checkbox"
                  checked={chainContinuation}
                  onChange={(event) => setChainContinuation(event.target.checked)}
                />
                <span>前の区間から続けて生成</span>
              </label>
            </div>
          </header>
          {continuationSource && (
            <div className="continuation-banner">
              <div>
                <b>継続元をセット中</b>
                <small>{continuationSource.text.slice(0, 60)}</small>
              </div>
              <button
                type="button"
                className="text-button"
                onClick={() => setContinuationSource(null)}
              >
                × 解除
              </button>
            </div>
          )}
          <ol className="track-list">
            {segments.map((segment, index) => {
              const durationClass =
                segment.estimatedSeconds > 60
                  ? "danger"
                  : segment.estimatedSeconds >= 50
                    ? "warn"
                    : "";
              return (
                <li key={segment.id} className={`track-item ${index === selectedSegment ? "selected" : ""}`}>
                  <button
                    type="button"
                    className={`track-row v5 ${index === selectedSegment ? "selected" : ""}`}
                    onClick={() => setSelectedSegment(index)}
                  >
                    <span className="track-number">{String(index + 1).padStart(2, "0")}</span>
                    <span className="track-text">{segment.text || "空の区間"}</span>
                    <span className="track-badges">
                      {segment.unclosedTags.length > 0 && (
                        <span
                          className="warn-badge"
                          title={`閉じ忘れ・対応不一致のタグ: ${segment.unclosedTags.join(", ")}`}
                        >
                          タグ注意
                        </span>
                      )}
                      {segment.estimatedSeconds > 0 && (
                        <span className={`duration-badge mono ${durationClass}`}>
                          約{segment.estimatedSeconds}秒
                        </span>
                      )}
                    </span>
                    <span className={`track-status ${trackStatus(index) === "生成中" ? "live" : ""}`}>
                      {trackStatus(index)}
                    </span>
                  </button>
                  <button
                    type="button"
                    className="track-play-one"
                    title={`区間 ${index + 1} だけを生成`}
                    disabled={busy || !ready || !segment.text.trim()}
                    onClick={() => void generateSingleSegment(index)}
                  >
                    ▶
                  </button>
                </li>
              );
            })}
          </ol>
          <div className="expression-editor">
            <FreeTagPalette
              pinnedTags={pinnedTags}
              savedOrder={tagOrder}
              onOrderChange={(order) => persistTagPrefs(order, pinnedTags)}
              onUnpin={unpinTag}
              onInsert={insertFreeTag}
              onOpenSearch={() => setTagSearchOpen(true)}
              onNotice={onNotice}
            />
          </div>
        </section>

        <div className="transport">
          <button
            type="button"
            className="rec-button"
            onClick={() => void generateAll()}
            disabled={busy || !ready}
          >
            <span className="rec-lamp" />
            {busy ? "生成中…" : "音声を生成"}
          </button>
          <button
            type="button"
            className="stop-button"
            onClick={stopGeneration}
            disabled={!busy}
          >
            ■ 停止
          </button>
          <span className="transport-status mono">
            {busy
              ? activeIndex !== null
                ? `${activeIndex + 1} / ${segments.length} 区間を生成しています`
                : "リテイクを生成しています…"
              : !ready
                ? ttsStatus?.running
                  ? "サーバーの起動を待っています"
                  : "サーバーが停止中です。右上の「サーバーを起動」から起動できます"
                : stopRequested
                  ? `停止しました（${doneCount}区間を生成）`
                  : `${segments.length}区間を順番に生成します`}
          </span>
        </div>

        <ResultsPanel
          generations={generations}
          busy={busy}
          ready={ready}
          onFavorite={favorite}
          onContinue={(item) => {
            setContinuationSource({
              audioPath: item.audioPath,
              text: item.text,
              label: item.voiceName,
            });
            onNotice({
              kind: "success",
              title: "継続元にセットしました",
              body: "次の生成はこの音声の続きとして生成されます。",
            });
          }}
          onRetake={(item) => void retakeGeneration(item)}
          onRestore={restoreConditions}
          onNotice={onNotice}
        />
      </div>

      <aside className="studio-side">
        <section className="deck">
          <header className="deck-head compact">
            <span className="deck-index">CH</span>
            <h2>声（誰が話すか）</h2>
          </header>
          <select
            value={voiceId}
            aria-label="使用するボイス"
            onChange={(event) => setVoiceId(event.target.value)}
          >
            {voices.map((voice) => (
              <option value={voice.id} key={voice.id}>
                {voice.name}
              </option>
            ))}
          </select>
          <div className="channel-strip">
            <VoiceAvatar voice={selectedVoice} />
            <div>
              <b>{selectedVoice?.name ?? "VoiceDesign（参照なし）"}</b>
              <small>
                {selectedVoice?.references.length
                  ? `参照音声 ${selectedVoice.references.length}件（クローン）`
                  : "声質プロンプト（VoiceDesign）"}
              </small>
            </div>
          </div>
          {selectedVoice?.voiceCaption && (
            <p className="channel-caption">
              {selectedVoice.voiceCaption}
              {selectedVoice.references.length > 0 && (
                <span className="caption-muted-note"> ※v5では参照音声がある場合は参照音声が優先されます</span>
              )}
            </p>
          )}
        </section>

        <section className="deck">
          <header className="deck-head compact">
            <span className="deck-index">DIR</span>
            <h2>演技（どう話すか）</h2>
            {styleCaption && (
              <button
                type="button"
                className="text-button side-clear"
                onClick={() => updateStyle("")}
              >
                クリア
              </button>
            )}
          </header>
          <div className="style-preset-chips">
            {STYLE_PRESETS.map((presetItem) => (
              <button
                key={presetItem.label}
                type="button"
                className={styleCaption === presetItem.value ? "active" : ""}
                onClick={() => updateStyle(presetItem.value)}
              >
                {presetItem.label}
              </button>
            ))}
          </div>
          <textarea
            className="style-caption-input"
            value={styleCaption}
            onChange={(event) => updateStyle(event.target.value)}
            placeholder="例：優しく穏やかで、少し照れながら囁くように話す（空欄でも可）"
            aria-label="演技指示（Style Caption）"
          />
        </section>

        <section className="deck">
          <header className="deck-head compact">
            <span className="deck-index">SET</span>
            <h2>プリセット</h2>
          </header>
          <select
            id="generation-preset"
            aria-label="生成設定"
            value={preset}
            onChange={(event) => setPreset(event.target.value)}
          >
            {PRESETS.map((item) => (
              <option value={item.id} key={item.id}>
                {item.label}：{item.note}
              </option>
            ))}
          </select>
          <small className="side-detail">{PRESETS.find((item) => item.id === preset)?.detail}</small>

          <button
            type="button"
            className="detail-accordion-toggle"
            onClick={() => setDetailOpen((current) => !current)}
          >
            <span>{detailOpen ? "▼ 詳細調整を閉じる" : "▶ 詳細調整（Seed・CFG）"}</span>
          </button>
          {detailOpen && (
            <div className="detail-accordion-body">
              <div className="detail-grid">
                <label className="field-label">
                  Seed（空欄=ランダム）
                  <input
                    type="number"
                    value={detail.seed}
                    placeholder={configDefaults?.seed != null ? String(configDefaults.seed) : "ランダム"}
                    onChange={(e) => setDetail((d) => ({ ...d, seed: e.target.value }))}
                  />
                </label>
                <label className="field-label">
                  ステップ数
                  <input
                    type="number"
                    min="1"
                    value={detail.numSteps}
                    placeholder={String(configDefaults?.numSteps ?? 40)}
                    onChange={(e) => setDetail((d) => ({ ...d, numSteps: e.target.value }))}
                  />
                </label>
                <label className="field-label">
                  Text CFG
                  <input
                    type="number"
                    step="0.5"
                    value={detail.cfgScaleText}
                    placeholder={String(configDefaults?.cfgScaleText ?? 3.0)}
                    onChange={(e) => setDetail((d) => ({ ...d, cfgScaleText: e.target.value }))}
                  />
                </label>
                <label className="field-label">
                  Speaker CFG
                  <input
                    type="number"
                    step="0.5"
                    value={detail.cfgScaleSpeaker}
                    placeholder={String(configDefaults?.cfgScaleSpeaker ?? 5.0)}
                    onChange={(e) => setDetail((d) => ({ ...d, cfgScaleSpeaker: e.target.value }))}
                  />
                </label>
                <label className="field-label">
                  Voice CFG
                  <input
                    type="number"
                    step="0.5"
                    value={detail.cfgScaleVoice}
                    placeholder={String(configDefaults?.cfgScaleVoice ?? 3.0)}
                    onChange={(e) => setDetail((d) => ({ ...d, cfgScaleVoice: e.target.value }))}
                  />
                </label>
                <label className="field-label">
                  Style CFG
                  <input
                    type="number"
                    step="0.5"
                    value={detail.cfgScaleStyle}
                    placeholder={String(configDefaults?.cfgScaleStyle ?? 5.0)}
                    onChange={(e) => setDetail((d) => ({ ...d, cfgScaleStyle: e.target.value }))}
                  />
                </label>
                <label className="field-label">
                  Tag CFG
                  <input
                    type="number"
                    step="0.5"
                    value={detail.cfgScaleTag}
                    placeholder={String(configDefaults?.cfgScaleTag ?? 5.0)}
                    onChange={(e) => setDetail((d) => ({ ...d, cfgScaleTag: e.target.value }))}
                  />
                </label>
              </div>
              <button
                type="button"
                className="text-button"
                onClick={() => setDetail(EMPTY_DETAIL)}
              >
                設定値に戻す
              </button>
            </div>
          )}
        </section>

        <section className="deck monitor">
          <header className="deck-head compact">
            <span className="deck-index">MON</span>
            <h2>モニター</h2>
          </header>
          <div className="lamp-row">
            <span className={`lamp ${serverState}`} />
            <span>サーバー</span>
            <b>{ttsStatus?.message ?? "確認中"}</b>
          </div>
          <div className="lamp-row">
            <span className={`lamp ${ttsStatus?.modelLoaded ? "ready" : "warning"}`} />
            <span>モデル</span>
            <b>{ttsStatus?.modelLoaded ? "読み込み済み" : "生成時に読み込み"}</b>
          </div>
        </section>
      </aside>

      <TagSearchModal
        open={tagSearchOpen}
        pinnedTags={pinnedTags}
        defaultTags={buildFreeTagItems([]).map((item) => item.tag)}
        onClose={() => setTagSearchOpen(false)}
        onInsert={insertFreeTag}
        onPin={(tag, label) => void pinTag(tag, label)}
      />
    </section>
  );
}

export function ResultsPanel({
  generations,
  busy,
  ready,
  onFavorite,
  onContinue,
  onRetake,
  onRestore,
  onNotice,
}: {
  generations: Generation[];
  busy: boolean;
  ready: boolean;
  onFavorite: (generation: Generation) => Promise<void>;
  onContinue: (generation: Generation) => void;
  onRetake: (generation: Generation) => void;
  onRestore: (generation: Generation) => void;
  onNotice: (notice: Notice) => void;
}) {
  return (
    <section className="deck results-deck">
      <header className="deck-head">
        <span className="deck-index">03</span>
        <h2>生成結果</h2>
        <span className="deck-note">お気に入り以外は3日後に自動で削除されます</span>
      </header>
      {!generations.length ? (
        <p className="results-empty">まだありません。生成するとここに波形で並びます。</p>
      ) : (
        <ol className="results-list">
          {generations.map((item, index) => (
            <li className="result-row" key={item.id}>
              <span className="track-number">{String(generations.length - index).padStart(2, "0")}</span>
              <div className="result-body">
                <WavePlayer
                  audioPath={item.audioPath}
                  peaks={item.peaks}
                  durationSeconds={item.durationSeconds}
                  exists={item.exists}
                />
                <p>{item.text}</p>
                <div className="result-footer">
                  <span className="result-meta mono">
                    {item.voiceName}
                    {item.styleCaption ? ` · 演技: ${item.styleCaption.slice(0, 28)}` : ""}
                    {` · ${nowLabel(item.createdAt)}`}
                    {item.seed != null && ` · SEED ${item.seed}`}
                    {item.continuedFrom && " · 継続生成"}
                  </span>
                  <div className="result-actions">
                    <button
                      type="button"
                      className="result-action-btn"
                      disabled={!item.exists}
                      onClick={() => onContinue(item)}
                      title="この音声の続きを生成する"
                    >
                      ここから続ける
                    </button>
                    <button
                      type="button"
                      className="result-action-btn"
                      disabled={busy || !ready}
                      onClick={() => onRetake(item)}
                      title="同じ文章・条件でもう1回生成する"
                    >
                      ↻ リテイク
                    </button>
                    <button
                      type="button"
                      className="result-action-btn"
                      onClick={() => onRestore(item)}
                      title="台本・ボイス・演技指示を編集欄へ戻す"
                    >
                      条件を戻す
                    </button>
                  </div>
                </div>
              </div>
              <button
                type="button"
                className={`favorite ${item.isFavorite ? "active" : ""}`}
                aria-label={item.isFavorite ? "お気に入り登録済み" : "お気に入りに追加"}
                onClick={() =>
                  void (item.isFavorite
                    ? onNotice({
                        kind: "warning",
                        title: "お気に入り",
                        body: "お気に入りを解除する場合は、お気に入り画面を使用してください。",
                      })
                    : onFavorite(item))
                }
              >
                {item.isFavorite ? "★" : "☆"}
              </button>
            </li>
          ))}
        </ol>
      )}
    </section>
  );
}
