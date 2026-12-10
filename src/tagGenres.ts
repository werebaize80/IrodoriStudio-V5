export type SubgenreDef = {
  id: string;
  label: string;
  keywords: string[];
};

export type GenreGroupDef = {
  id: string;
  label: string;
  subgenres: SubgenreDef[];
};

export const TAG_GENRE_GROUPS: GenreGroupDef[] = [
  {
    id: "emotion",
    label: "感情・気分",
    subgenres: [
      { id: "emo_joy", label: "喜び・楽しさ", keywords: ["happy", "joy", "cheerful", "excited", "amused", "嬉し", "楽し", "陽気", "興奮"] },
      { id: "emo_anger", label: "怒り・苛立ち", keywords: ["angry", "annoyed", "irritated", "aggressive", "怒", "苛立", "不満", "威圧"] },
      { id: "emo_sad", label: "悲しみ・切なさ", keywords: ["sad", "melanchol", "lonely", "sorrow", "悲し", "切な", "寂し", "憂鬱"] },
      { id: "emo_shy", label: "照れ・甘え・からかい", keywords: ["shy", "embarrass", "fluster", "teas", "affectionate", "coy", "照れ", "恥ずかし", "甘え", "からか"] },
      { id: "emo_anxious", label: "不安・焦り・緊張", keywords: ["nervous", "anxious", "worried", "hesitant", "panicked", "不安", "焦", "緊張", "動揺", "戸惑"] },
      { id: "emo_surprise", label: "驚き・安堵", keywords: ["surprised", "shocked", "relieved", "amazed", "驚", "びっくり", "安堵", "ほっと"] },
    ],
  },
  {
    id: "laugh_cry",
    label: "笑い・泣き",
    subgenres: [
      { id: "lc_giggle", label: "含み笑い・くすくす", keywords: ["giggle", "chuckle", "snicker", "含み笑い", "くすくす", "忍び笑い"] },
      { id: "lc_laugh", label: "笑い声・爆笑", keywords: ["laugh", "笑い", "笑う", "笑い声"] },
      { id: "lc_cry", label: "泣き・涙声", keywords: ["cry", "tearful", "weep", "泣", "涙"] },
      { id: "lc_sob", label: "嗚咽・しゃくり上げ", keywords: ["sob", "sniffle", "嗚咽", "すすり泣", "鼻をすす"] },
    ],
  },
  {
    id: "breath",
    label: "呼吸・口元",
    subgenres: [
      { id: "br_sigh", label: "ため息・吐息", keywords: ["sigh", "exhale", "exhalation", "breathy", "ため息", "吐息", "息混じり"] },
      { id: "br_gasp", label: "息をのむ・吸気", keywords: ["gasp", "inhale", "inhalation", "息をの", "息を吸"] },
      { id: "br_pant", label: "息切れ・荒い息", keywords: ["pant", "breathless", "息切れ", "荒い息", "あえ"] },
      { id: "br_mouth", label: "リップ音・飲み込む", keywords: ["lip", "smack", "swallow", "gulp", "wet mouth", "kiss", "リップ", "口音", "舌", "飲み込"] },
      { id: "br_yawn", label: "あくび・咳・うめき", keywords: ["yawn", "cough", "groan", "moan", "grunt", "あくび", "咳", "うめき", "唸り"] },
    ],
  },
  {
    id: "tone",
    label: "声質・強弱",
    subgenres: [
      { id: "tn_whisper", label: "囁き・小声", keywords: ["whisper", "hushed", "quiet", "囁", "ささや", "小声"] },
      { id: "tn_loud", label: "叫び・力強い", keywords: ["shout", "yell", "loud", "forceful", "intense", "叫", "大声", "力強"] },
      { id: "tn_gentle", label: "優しい・穏やか", keywords: ["gentle", "soft", "calm", "warm", "soothing", "tender", "優し", "穏やか", "柔らか", "温か"] },
      { id: "tn_sleepy", label: "眠そう・気だるげ", keywords: ["sleepy", "drowsy", "tired", "weary", "lazy", "眠", "だる", "疲れ"] },
      { id: "tn_shaky", label: "震え・かすれ", keywords: ["trembl", "shaky", "raspy", "husky", "strained", "震え", "かすれ", "しわがれ", "張り詰"] },
    ],
  },
  {
    id: "pacing",
    label: "話し方・間",
    subgenres: [
      { id: "pc_fast", label: "早口・急ぎ", keywords: ["fast", "rapid", "rushed", "hurried", "早口", "急", "速"] },
      { id: "pc_slow", label: "ゆっくり・間", keywords: ["slow", "measured", "deliberate", "pause", "drawn-out", "ゆっくり", "間", "沈黙"] },
      { id: "pc_narr", label: "朗読・丁寧", keywords: ["narration", "narrative", "formal", "clear", "crisp", "朗読", "ナレーション", "丁寧"] },
      { id: "pc_quest", label: "疑問・感嘆・鼻歌", keywords: ["question", "exclaim", "hum", "疑問", "問いかけ", "鼻歌", "ハミング"] },
    ],
  },
  {
    id: "space",
    label: "空間・距離感",
    subgenres: [
      { id: "sp_muffled", label: "こもり・口を塞ぐ", keywords: ["muffled", "close-mic", "intimate", "こも", "塞", "近い", "親密"] },
      { id: "sp_distant", label: "遠い・反響・電話", keywords: ["distant", "echo", "reverb", "phone", "radio", "遠", "反響", "エコー", "電話"] },
    ],
  },
];
