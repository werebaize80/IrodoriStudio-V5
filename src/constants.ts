import type { FreeTagItem, ModelFamily, Page, ScopedTag } from "./types";

export const NOTICE_VERSION = "2026-09-04-v1";
export const CLONING_NOTICE = `音声クローン利用時の注意

第三者の明示的な同意、または必要な権利を得ていない音声のクローン・なりすましは禁止しています。

詐欺、虚偽情報の作成、本人の発言であると誤認させる目的での利用は禁止しています。

生成した音声を公開・配布する場合は、必要な権利や許可を利用者自身で確認してください。

本アプリの利用にあたっては、法令および利用規約を遵守してください。違法行為や規約に反する利用については、利用者自身が責任を負います。`;

export const SCOPED_TAGS: ScopedTag[] = [
  { id: "whisper", tag: "whisper", label: "囁き", description: "選択範囲を囁き声で発話（<whisper>）" },
  { id: "emphasis", tag: "emphasis", label: "強調", description: "選択範囲を強調して発話（<emphasis>）" },
  { id: "soft", tag: "soft", label: "優しく", description: "選択範囲を柔らかく控えめに発話（<soft>）" },
  { id: "fast", tag: "fast", label: "早口", description: "選択範囲を速いテンポで発話（<fast>）" },
  { id: "slow", tag: "slow", label: "ゆっくり", description: "選択範囲をゆっくり発話（<slow>）" },
  { id: "stress", tag: "stress", label: "強勢", description: "単語・フレーズにアクセントを置く（<stress>）" },
  { id: "forceful", tag: "forceful", label: "力強く", description: "選択範囲に力を込めて発話（<forceful>）" },
];

export const DEFAULT_FREE_TAGS: FreeTagItem[] = [
  { tag: "breathy giggle", label: "含み笑い", description: "息混じりのくすくす笑い", tier: 1 },
  { tag: "chuckle", label: "小さく笑う", description: "軽いくすっとした笑い", tier: 1 },
  { tag: "laughing", label: "笑い声", description: "明るい笑い声", tier: 1 },
  { tag: "airy sigh", label: "ため息", description: "空気を含んだため息", tier: 1 },
  { tag: "audible inhale", label: "息を吸う", description: "はっきり聞こえる吸気", tier: 1 },
  { tag: "audible gasp", label: "息をのむ", description: "驚きの吸気（Gasp）", tier: 1 },
  { tag: "breathless", label: "息切れ", description: "息が上がった状態", tier: 1 },
  { tag: "heavy panting", label: "荒い呼吸", description: "激しい息遣い", tier: 1 },
  { tag: "crying", label: "泣き声", description: "泣きながら話す", tier: 1 },
  { tag: "choked sob", label: "嗚咽", description: "声を詰まらせた泣き", tier: 1 },
  { tag: "half-whispered", label: "小声・半囁き", description: "吐息まじりの半囁き", tier: 1 },
  { tag: "soft", label: "優しく", description: "柔らかな声色", tier: 1 },
  { tag: "gentle", label: "穏やか", description: "落ち着いた優しい口調", tier: 1 },
  { tag: "calm", label: "落ち着き", description: "静かで安定した話し方", tier: 1 },
  { tag: "warm", label: "温かみ", description: "親しみのある温かいトーン", tier: 1 },
  { tag: "shouting", label: "叫び", description: "大きな声・叫ぶ", tier: 1 },
  { tag: "angry", label: "怒り", description: "怒りを込めた口調", tier: 1 },
  { tag: "annoyed", label: "苛立ち", description: "少し不満げなトーン", tier: 1 },
  { tag: "melancholic", label: "切ない", description: "物悲しい雰囲気", tier: 1 },
  { tag: "shy", label: "照れ", description: "恥ずかしそうな口調", tier: 1 },
  { tag: "flustered", label: "動揺", description: "慌ててうろたえた様子", tier: 1 },
  { tag: "gently teasing", label: "からかう", description: "優しくからかうように", tier: 1 },
  { tag: "nervous", label: "緊張", description: "不安げ・緊張した様子", tier: 1 },
  { tag: "worried", label: "心配", description: "気がかりそうな話し方", tier: 1 },
  { tag: "surprised", label: "驚き", description: "びっくりした反応", tier: 1 },
  { tag: "sleepy", label: "眠そう", description: "眠気で気だるげな声", tier: 1 },
  { tag: "lip smack", label: "リップ音", description: "口を開く微細な音", tier: 1 },
  { tag: "muffled", label: "こもった声", description: "口を塞いだ・遠い音", tier: 1 },
  { tag: "brief pause", label: "短い間", description: "セリフ内の自然な間", tier: 1 },
  { tag: "calm narration", label: "朗読", description: "落ち着いたナレーション", tier: 1 },
  { tag: "cheerful", label: "楽しげ", description: "明るく陽気なトーン", tier: 1 },
  { tag: "excited", label: "興奮・ウキウキ", description: "テンション高めの話し方", tier: 1 },
  { tag: "relieved", label: "安堵", description: "ほっとした息と口調", tier: 1 },
  { tag: "questioning", label: "疑問", description: "問いかけるような語尾", tier: 1 },
  { tag: "soft hum", label: "相槌・ハミング", description: "柔らかな鼻歌・んー", tier: 1 },
];

export const STYLE_PRESETS: { label: string; value: string }[] = [
  { label: "自然・標準", value: "自然で落ち着いた話し方。" },
  { label: "優しく穏やか", value: "優しく穏やかで、親しみのある丁寧な話し方。" },
  { label: "囁き・親密", value: "耳元で囁くような、息づかいの近い親密な話し方。" },
  { label: "明るく元気", value: "明るく楽しげで、少しテンポの速い元気な話し方。" },
  { label: "甘える・からかい", value: "少し甘えたりからかったりするような、柔らかな話し方。" },
  { label: "焦り・動揺", value: "少し慌てて動揺した、息遣いの荒い話し方。" },
  { label: "眠そう・気だるげ", value: "眠そうで力の抜けた、ゆっくり気だるげな話し方。" },
  { label: "朗読・解説", value: "明瞭で聞き取りやすい、落ち着いたナレーション調。" },
];

export const navItems: { page: Page; label: string; detail: string }[] = [
  { page: "generate", label: "音声生成", detail: "v5 演技指示・音声合成" },
  { page: "favorites", label: "お気に入り", detail: "保存した音声" },
  { page: "voices", label: "ボイス管理", detail: "参照音声と声質設定" },
  { page: "settings", label: "設定", detail: "モデル・サーバー・環境確認" },
  { page: "license", label: "ライセンス", detail: "利用条件と第三者通知" },
];

export const MODEL_FAMILIES: ModelFamily[] = [
  {
    id: "v5-small",
    label: "Irodori-TTS v5 Small",
    normal: "Aratako/Irodori-TTS-v5-Small",
    quantized: "Aratako/Irodori-TTS-v5-Small-Quantized/int8-weight-only",
    normalRevision: "3cb234a8a617ae9acfbb96daf86580800ba4e482",
    quantizedRevision: "7d55569c9b1c54fc2713a4cf93e8d7d21187b3f1",
  },
];

export const PRESETS = [
  { id: "standard", label: "標準", note: "設定どおり", detail: "設定画面の「生成ステップ数」で生成します" },
  {
    id: "quality",
    label: "高品質",
    note: "ステップ数1.5倍",
    detail: "生成ステップ数を1.5倍（最大100）にして丁寧に生成します。時間も約1.5倍かかります",
  },
];

export const INSTALL_ORDER = ["runtime", "python", "sources", "dependencies", "model", "ffmpeg"] as const;
export const INSTALL_LABELS: Record<string, string> = {
  runtime: "実行環境",
  python: "Python 3.12",
  sources: "音声生成プログラム",
  dependencies: "必要な部品",
  model: "音声モデル",
  ffmpeg: "音声変換機能",
};

export const INITIAL_DRAFT_TEXT = "こんにちは。IrodoriStudio V5で音声を生成します。";
export const DRAFT_TEXT_KEY = "irodoriStudioV5.draftText";
export const DRAFT_STYLE_KEY = "irodoriStudioV5.styleCaption";
