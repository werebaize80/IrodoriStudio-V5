export type Page = "generate" | "favorites" | "voices" | "settings" | "license";
export type ServiceState = "ready" | "processing" | "warning" | "error";
export type SplitMode = "blank-line" | "newline";

export type PortablePaths = {
  root: string;
  data: string;
  voices: string;
  favorites: string;
  history: string;
  temp: string;
  models: string;
  logs: string;
};

export type ComponentStatus = {
  id: string;
  label: string;
  installed: boolean;
  required: boolean;
  detail: string;
};

export type EnvironmentInfo = {
  windows: string;
  architecture: string;
  cpu: string;
  gpu: string;
  cudaAvailable: boolean;
  bf16Supported?: boolean;
  python: string;
  uv: string;
  ffmpeg: string;
  freeSpaceGb: number | null;
  writable: boolean;
  irodoriRoot: string;
  serverRoot: string;
  components?: ComponentStatus[];
};

export type AppState = {
  setupRequired: boolean;
  noticeVersion: string;
  noticeAcknowledgedAt: string | null;
  paths: PortablePaths;
  environment: EnvironmentInfo;
};

export type PinnedTag = {
  id: string;
  label: string;
  tag: string;
};

export type TagPalettePrefs = {
  order: string[];
  pinnedTags: PinnedTag[];
};

export type TtsConfig = {
  serverRoot: string;
  irodoriRoot: string;
  pythonPath: string;
  voicesDir: string;
  portableRoot?: string;
  serverUrl: string;
  port: number;
  apiKey: string;
  model: string;
  modelRevision: string;
  defaultVoice: string;
  speed: number;
  numSteps: number;
  cfgScaleText: number;
  cfgScaleSpeaker: number;
  cfgScaleVoice: number;
  cfgScaleStyle: number;
  cfgScaleTag: number;
  seed: number | null;
  modelPrecision: string;
  codecPrecision: string;
  modelDevice: string;
  codecDevice: string;
  schedule: string;
  swayCoefficient: number;
  autoStart: boolean;
  stopOnExit: boolean;
  tagPaletteOrder?: string[];
  pinnedTags?: PinnedTag[];
  splitMode?: SplitMode;
};

export type TtsStatus = {
  healthy: boolean;
  running: boolean;
  ownedByStudio: boolean;
  pid: number | null;
  port: number;
  modelLoaded: boolean;
  message: string;
};

export type Voice = {
  id: string;
  name: string;
  iconPath: string | null;
  iconDataUrl?: string | null;
  voiceCaption: string;
  references: string[];
  updatedAt: string;
};

export type VoiceDraft = Omit<Voice, "id" | "updatedAt"> & { id: string | null };

export type ScopedTag = {
  id: string;
  tag: string;
  label: string;
  description: string;
};

export type FreeTagItem = {
  tag: string;
  label: string;
  description: string;
  tier: number;
  pinned?: boolean;
  pinId?: string;
};

export type Segment = {
  id: string;
  text: string;
  estimatedSeconds: number;
  unclosedTags: string[];
};

export type ContinuationSource = {
  audioPath: string;
  text: string;
  label?: string;
};

export type Generation = {
  id: string;
  audioPath: string;
  peaks: number[];
  text: string;
  voiceId: string | null;
  voiceName: string;
  voiceCaption: string;
  styleCaption: string;
  seed: number | null;
  preset: string;
  model: string;
  modelRevision: string;
  createdAt: string;
  isFavorite: boolean;
  exists: boolean;
  durationSeconds: number | null;
  continuedFrom?: string | null;
};

export type TagCsvEntry = {
  tag: string;
  tier: number;
  translated: string;
};

export type TagSearchResponse = {
  total: number;
  items: TagCsvEntry[];
  subgenreCounts: Record<string, number>;
  source: string;
};

export type Notice = {
  kind: "error" | "warning" | "success";
  title: string;
  body: string;
  detail?: string;
  action?: { label: string; onClick: () => Promise<void> };
};

export type HuggingFaceModel = {
  id: string;
  downloads: number | null;
  likes: number | null;
  installable: string[];
};

export type ModelInstallProgress = {
  model: string;
  file: string;
  percent: number;
  downloadedBytes: number;
  totalBytes: number;
};

export type ModelFamily = {
  id: string;
  label: string;
  normal: string;
  quantized: string;
  normalRevision: string;
  quantizedRevision: string;
};
