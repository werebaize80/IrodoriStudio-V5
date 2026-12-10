import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import type {
  FreeTagItem,
  Generation,
  Notice,
  PinnedTag,
  Segment,
  ServiceState,
  SplitMode,
  TtsStatus,
} from "./types";
import {
  DEFAULT_FREE_TAGS,
  DRAFT_STYLE_KEY,
  DRAFT_TEXT_KEY,
  INITIAL_DRAFT_TEXT,
  SCOPED_TAGS,
} from "./constants";

export function isTauriRuntime() {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return invoke<T>(command, args);
}

export function errorText(error: unknown) {
  return typeof error === "string"
    ? error
    : error instanceof Error
      ? error.message
      : JSON.stringify(error);
}

export function isUnsupportedCudaKernel(value: string) {
  const message = value.toLowerCase();
  return (
    message.includes("no kernel image is available for execution on the device") ||
    message.includes("cudaerrornokernelimagefordevice")
  );
}

export function nowLabel(value: string) {
  const date =
    typeof value === "string" && value.startsWith("unix:")
      ? new Date(Number(value.slice(5)) * 1000)
      : new Date(value);
  return Number.isNaN(date.getTime())
    ? "日時不明"
    : new Intl.DateTimeFormat("ja-JP", { dateStyle: "medium", timeStyle: "short" }).format(date);
}

export function audioFileSrc(audioPath: string | null | undefined) {
  if (!audioPath) return "";
  return isTauriRuntime() ? convertFileSrc(audioPath) : audioPath;
}

export function normalizeGeneration(value: unknown): Generation {
  const raw = value && typeof value === "object" ? (value as Record<string, unknown>) : {};
  const peaks = Array.isArray(raw.peaks)
    ? raw.peaks.filter((item): item is number => typeof item === "number" && Number.isFinite(item))
    : [];
  return {
    id: typeof raw.id === "string" ? raw.id : "",
    audioPath: typeof raw.audioPath === "string" ? raw.audioPath : "",
    peaks,
    text: typeof raw.text === "string" ? raw.text : "",
    voiceId: typeof raw.voiceId === "string" ? raw.voiceId : null,
    voiceName:
      typeof raw.voiceName === "string" && raw.voiceName ? raw.voiceName : "VoiceDesign（参照なし）",
    voiceCaption: typeof raw.voiceCaption === "string" ? raw.voiceCaption : "",
    styleCaption: typeof raw.styleCaption === "string" ? raw.styleCaption : "",
    seed: typeof raw.seed === "number" ? raw.seed : null,
    preset: typeof raw.preset === "string" ? raw.preset : "標準",
    model: typeof raw.model === "string" ? raw.model : "",
    modelRevision: typeof raw.modelRevision === "string" ? raw.modelRevision : "",
    createdAt: typeof raw.createdAt === "string" ? raw.createdAt : new Date().toISOString(),
    isFavorite: raw.isFavorite === true,
    exists: raw.exists !== false,
    durationSeconds: typeof raw.durationSeconds === "number" ? raw.durationSeconds : null,
    continuedFrom: typeof raw.continuedFrom === "string" ? raw.continuedFrom : null,
  };
}

export function readDraftText() {
  try {
    return localStorage.getItem(DRAFT_TEXT_KEY) ?? INITIAL_DRAFT_TEXT;
  } catch {
    return INITIAL_DRAFT_TEXT;
  }
}

export function saveDraftText(text: string) {
  try {
    localStorage.setItem(DRAFT_TEXT_KEY, text);
  } catch {
    /* 保存できない環境でも入力は継続する */
  }
}

export function readDraftStyle() {
  try {
    return localStorage.getItem(DRAFT_STYLE_KEY) ?? "";
  } catch {
    return "";
  }
}

export function saveDraftStyle(styleCaption: string) {
  try {
    localStorage.setItem(DRAFT_STYLE_KEY, styleCaption);
  } catch {
    /* ignore */
  }
}

export function buildFreeTagItems(pinnedTags: PinnedTag[]): FreeTagItem[] {
  const baseKeys = new Set(DEFAULT_FREE_TAGS.map((item) => item.tag.toLowerCase()));
  const pinned: FreeTagItem[] = pinnedTags
    .filter((pin) => !baseKeys.has(pin.tag.toLowerCase()))
    .map((pin) => ({
      tag: pin.tag,
      label: pin.label || pin.tag,
      description: `[${pin.tag}]（ピン留め）`,
      tier: 1,
      pinned: true,
      pinId: pin.id,
    }));
  return [...DEFAULT_FREE_TAGS, ...pinned];
}

export function normalizeTagOrder(saved: unknown, allItems: FreeTagItem[]) {
  const defaultOrder = allItems.map((item) => item.tag);
  if (!Array.isArray(saved)) return defaultOrder;
  const known = new Set(defaultOrder);
  const order = saved.filter((tag): tag is string => typeof tag === "string" && known.has(tag));
  return [...order, ...defaultOrder.filter((tag) => !order.includes(tag))];
}

export function sameTagOrder(left: string[], right: string[]) {
  return left.length === right.length && left.every((tag, index) => tag === right[index]);
}

export function moveTagInOrder(
  order: string[],
  draggedTag: string,
  targetTag: string,
  placeAfter: boolean,
) {
  const next = order.filter((tag) => tag !== draggedTag);
  const targetIndex = next.indexOf(targetTag);
  if (targetIndex < 0) return order;
  next.splice(targetIndex + (placeAfter ? 1 : 0), 0, draggedTag);
  return next;
}

const SCOPED_NAMES = new Set(SCOPED_TAGS.map((item) => item.tag));

/** 読み上げ文字数の概算用: `[...]` と `<...>` タグを除いた実文字数から秒数目安を出す（約6文字/秒）。 */
export function estimateSegmentSeconds(segmentText: string): number {
  const plain = segmentText
    .replace(/\[[^\[\]]*\]/gu, "")
    .replace(new RegExp(`<\\/?(?:${SCOPED_TAGS.map((t) => t.tag).join("|")})>`, "gu"), "")
    .replace(/\s+/gu, "");
  if (!plain.length) return 0;
  return Math.max(1, Math.round(plain.length / 6));
}

/** `[...]` 内の記述を除外し、範囲タグの閉じ忘れ・開き忘れを検出する。 */
export function findUnclosedTags(segmentText: string): string[] {
  const masked = segmentText.replace(/\[[^\[\]]*\]/gu, "");
  const regex = new RegExp(`<(\\/?)(${SCOPED_TAGS.map((t) => t.tag).join("|")})>`, "gu");
  const stack: string[] = [];
  const unmatched: string[] = [];
  for (const match of masked.matchAll(regex)) {
    const closing = Boolean(match[1]);
    const name = match[2];
    if (!SCOPED_NAMES.has(name)) continue;
    if (!closing) {
      stack.push(name);
    } else {
      const idx = stack.lastIndexOf(name);
      if (idx >= 0) {
        for (let i = idx + 1; i < stack.length; i += 1) {
          unmatched.push(stack[i]);
        }
        stack.length = idx;
      } else {
        unmatched.push(`/${name}`);
      }
    }
  }
  return Array.from(new Set([...unmatched, ...stack]));
}

export function analyzeText(text: string, splitMode: SplitMode = "blank-line"): Segment[] {
  const rawChunks =
    splitMode === "newline"
      ? text.split(/\r?\n/u)
      : text.split(/\r?\n\s*\r?\n/u);
  const chunks = rawChunks.map((value) => value.trim()).filter(Boolean);
  return (chunks.length ? chunks : [text.trim() || ""]).map((value, index) => ({
    id: `segment-${index}`,
    text: value,
    estimatedSeconds: estimateSegmentSeconds(value),
    unclosedTags: findUnclosedTags(value),
  }));
}

export function segmentIndexAt(text: string, offset: number, splitMode: SplitMode = "blank-line") {
  const prefix = text.slice(0, offset);
  const parts =
    splitMode === "newline"
      ? prefix.split(/\r?\n/u)
      : prefix.split(/\r?\n\s*\r?\n/u);
  parts.pop();
  return parts.filter((part) => part.trim()).length;
}

export function serviceState(status: TtsStatus | null): ServiceState {
  if (!status) return "warning";
  if (status.healthy) return "ready";
  if (status.running) return "processing";
  return "error";
}

export function formatBytes(value: number) {
  if (!value) return "サイズ不明";
  const units = ["B", "KB", "MB", "GB"];
  let amount = value;
  let index = 0;
  while (amount >= 1024 && index < units.length - 1) {
    amount /= 1024;
    index += 1;
  }
  return `${amount.toFixed(index > 1 ? 1 : 0)} ${units[index]}`;
}

export function estimateRequiredGb(missingIds: string[], cuda: boolean) {
  const sizes: Record<string, number> = {
    runtime: 0.1,
    python: 0.1,
    sources: 0.1,
    dependencies: cuda ? 6 : 2,
    model: 3,
    ffmpeg: 0.3,
  };
  const total = missingIds.reduce((sum, id) => sum + (sizes[id] ?? 0), 0);
  return total > 0 ? Math.ceil(total) : 0;
}

export function pathLabel(key: string) {
  return (
    (
      {
        root: "アプリルート",
        data: "データ",
        voices: "ボイス",
        favorites: "お気に入り",
        history: "履歴",
        temp: "一時音声",
        models: "モデル",
        logs: "ログ",
      } as Record<string, string>
    )[key] ?? key
  );
}

export type RecordedAppError = {
  at: string;
  title: string;
  body: string;
  detail?: string;
};

const MAX_RECORDED_ERRORS = 20;
const recentAppErrors: RecordedAppError[] = [];

export function recordAppError(title: string, body: string, detail?: string) {
  const entry: RecordedAppError = {
    at: new Date().toLocaleString("ja-JP"),
    title,
    body,
    detail: detail?.trim() ? detail.trim() : undefined,
  };
  const last = recentAppErrors[recentAppErrors.length - 1];
  if (
    last &&
    last.title === entry.title &&
    last.body === entry.body &&
    last.detail === entry.detail
  ) {
    return;
  }
  recentAppErrors.push(entry);
  if (recentAppErrors.length > MAX_RECORDED_ERRORS) {
    recentAppErrors.splice(0, recentAppErrors.length - MAX_RECORDED_ERRORS);
  }
}

export function getRecentAppErrors(): RecordedAppError[] {
  return [...recentAppErrors];
}

export function errorReportText(notice: Notice) {
  return [
    `IrodoriStudio V5 エラー報告`,
    `発生日時: ${new Date().toLocaleString("ja-JP")}`,
    `タイトル: ${notice.title}`,
    `メッセージ: ${notice.body}`,
    notice.detail ? `詳細:\n${notice.detail}` : "詳細: なし",
  ].join("\n");
}

export async function buildFullDiagnosticReport(activeNotice?: Notice | null): Promise<string> {
  const sections: string[] = [
    `=== IrodoriStudio V5 エラー・診断ログ ===`,
    `取得日時: ${new Date().toLocaleString("ja-JP")}`,
  ];

  if (activeNotice) {
    sections.push(
      [
        "",
        "[現在のエラー]",
        `種別: ${activeNotice.kind}`,
        `タイトル: ${activeNotice.title}`,
        `メッセージ: ${activeNotice.body}`,
        activeNotice.detail ? `詳細:\n${activeNotice.detail}` : "詳細: なし",
      ].join("\n"),
    );
  }

  if (recentAppErrors.length > 0) {
    const lines = ["", `[アプリ内の直近エラー (${recentAppErrors.length}件)]`];
    for (const err of recentAppErrors) {
      lines.push(`- ${err.at} | ${err.title}: ${err.body}`);
      if (err.detail && err.detail !== err.body) {
        lines.push(`  詳細: ${err.detail}`);
      }
    }
    sections.push(lines.join("\n"));
  }

  if (isTauriRuntime()) {
    try {
      const backendReport = await call<string>("get_diagnostic_report");
      sections.push("", backendReport);
    } catch (error) {
      sections.push("", `[診断情報取得エラー]\n${errorText(error)}`);
    }
  } else {
    sections.push("", "[PC環境]\nプレビュー環境（Tauriランタイム外）");
  }

  return sections.join("\n");
}

export async function copyText(value: string) {
  try {
    await navigator.clipboard.writeText(value);
    return true;
  } catch {
    const textarea = document.createElement("textarea");
    textarea.value = value;
    textarea.style.position = "fixed";
    textarea.style.opacity = "0";
    document.body.appendChild(textarea);
    textarea.focus();
    textarea.select();
    const copied = document.execCommand("copy");
    textarea.remove();
    return copied;
  }
}

export function safeFileName(value: string) {
  return value.replace(/[<>:"\\/|?*\u0000-\u001F]/gu, "_").trim() || "irodori-audio";
}

export function fileToData(file: File) {
  return new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result).split(",")[1] ?? "");
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
}

export function formatSeconds(value: number | null | undefined) {
  if (value == null || !Number.isFinite(value)) return "--:--";
  const total = Math.max(0, Math.round(value * 10) / 10);
  const minutes = Math.floor(total / 60);
  const seconds = (total % 60).toFixed(1).padStart(4, "0");
  return `${minutes}:${seconds}`;
}

export function explainError(detail: string): string {
  const text = detail.toLowerCase();
  const rules: [RegExp, string][] = [
    [
      /unknown keys in 'checkpoint model_config'|新しい形式のモデル|v4\.1以前/u,
      "このモデルは、IrodoriStudio V5で読み込めない形式です。設定 → モデルで v5 対応のモデルを選んでください。",
    ],
    [
      /unsupported precision|precision='bf16' currently requires|bf16 is not supported|bfloat16 is not supported/u,
      "選んだ精度はこのPCでは使えません。設定 → モデルで精度を fp32 にしてください。",
    ],
    [
      /out of memory|outofmemoryerror|cuda error: out of memory/u,
      "GPUのメモリ（VRAM）が足りません。量子化モデルを使うか、他のアプリを閉じてからもう一度試してください。",
    ],
    [
      /no space left|errno 28|os error 112|ディスクに十分な空き領域がありません/u,
      "保存先のドライブの空き容量が足りません。不要なファイルを削除してから、もう一度実行してください。",
    ],
    [
      /sha-256不一致|サイズが一致しません|想定と異なるため中止/u,
      "ダウンロードしたファイルが壊れているか、配布元のファイルと一致しませんでした。もう一度実行してください。",
    ],
    [
      /access is denied|アクセスが拒否|permission denied|os error 5\b|being used by another process|別のプロセスが使用中/u,
      "ファイルにアクセスできませんでした。アプリを置いたフォルダに書き込めるか、セキュリティソフトがブロックしていないか確認してください。",
    ],
    [
      /lockfile|uv\.lock|no solution found|failed to (?:build|prepare)|because .* depends on/u,
      "必要な部品（Pythonパッケージ）の準備で問題が起きました。エラー報告をコピーして開発者に送ってください。",
    ],
    [
      /connection refused|serverへ接続できない|音声生成サーバーに接続できません|actively refused/u,
      "音声生成サーバーに接続できません。右上の「サーバーを起動」から起動してください。",
    ],
    [
      /dns|name or service not known|could not resolve|timed out|connection reset|connect error|error sending request|ダウンロードに失敗|通信が途切れ|接続できません: /u,
      "インターネットに接続できないか、通信が途中で切れました。接続を確認して、もう一度実行してください（途中までのダウンロードは再開されます）。",
    ],
  ];
  const matched = rules.find(([pattern]) => pattern.test(text));
  return matched
    ? matched[1]
    : "原因は下の詳細に表示しています。解決しない場合は「エラー報告をコピー」して開発者に送ってください。";
}
