import { type MouseEvent, useEffect, useRef, useState } from "react";
import { audioFileSrc, call, errorText, formatSeconds, isTauriRuntime } from "../utils";

const BARS = 96;

function decodeBase64ToBlobUrl(base64: string): string {
  const binary = atob(base64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) {
    bytes[i] = binary.charCodeAt(i);
  }
  return URL.createObjectURL(new Blob([bytes], { type: "audio/wav" }));
}

/** 波形つきの再生ボタン。Tauriのassetプロトコル経由でローカルWAVを直接再生し、失敗時はIPC経由でフォールバック再生する。 */
export function WavePlayer({
  audioPath,
  peaks,
  durationSeconds,
  exists = true,
}: {
  audioPath: string;
  peaks: number[];
  durationSeconds: number | null;
  exists?: boolean;
}) {
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const blobUrlRef = useRef<string | null>(null);
  const fallbackAttemptedRef = useRef(false);
  const [playing, setPlaying] = useState(false);
  const [position, setPosition] = useState(0);
  const [duration, setDuration] = useState(durationSeconds ?? 0);
  const [playError, setPlayError] = useState<string | null>(null);
  const source = exists && audioPath ? audioFileSrc(audioPath) : "";

  useEffect(() => {
    setDuration(durationSeconds ?? 0);
  }, [durationSeconds]);

  useEffect(() => {
    setPlaying(false);
    setPosition(0);
    setPlayError(null);
    fallbackAttemptedRef.current = false;
    if (!source) {
      audioRef.current = null;
      return;
    }
    const audio = new Audio(source);
    audioRef.current = audio;
    const onTime = () => setPosition(audio.currentTime);
    const onMeta = () => Number.isFinite(audio.duration) && setDuration(audio.duration);
    const onPlay = () => {
      setPlaying(true);
      setPlayError(null);
    };
    const onPause = () => setPlaying(false);
    const onEnd = () => {
      setPlaying(false);
      setPosition(0);
    };
    audio.addEventListener("timeupdate", onTime);
    audio.addEventListener("loadedmetadata", onMeta);
    audio.addEventListener("play", onPlay);
    audio.addEventListener("pause", onPause);
    audio.addEventListener("ended", onEnd);
    return () => {
      audio.pause();
      audio.removeEventListener("timeupdate", onTime);
      audio.removeEventListener("loadedmetadata", onMeta);
      audio.removeEventListener("play", onPlay);
      audio.removeEventListener("pause", onPause);
      audio.removeEventListener("ended", onEnd);
      if (blobUrlRef.current) {
        URL.revokeObjectURL(blobUrlRef.current);
        blobUrlRef.current = null;
      }
      audioRef.current = null;
    };
  }, [source, audioPath]);

  async function loadFallbackBlobUrl(audio: HTMLAudioElement): Promise<boolean> {
    if (blobUrlRef.current) {
      audio.src = blobUrlRef.current;
      audio.load();
      return true;
    }
    const base64 = await call<string>("read_audio_base64", { audioPath });
    if (audioRef.current !== audio) return false;
    const blobUrl = decodeBase64ToBlobUrl(base64);
    blobUrlRef.current = blobUrl;
    audio.src = blobUrl;
    audio.load();
    return true;
  }

  async function startPlayback(audio: HTMLAudioElement, seekSeconds?: number) {
    if (seekSeconds !== undefined && Number.isFinite(seekSeconds)) {
      audio.currentTime = seekSeconds;
      setPosition(seekSeconds);
    }
    try {
      await audio.play();
      setPlaying(true);
      setPlayError(null);
    } catch (primaryError) {
      if (audioRef.current !== audio) return;
      if (!fallbackAttemptedRef.current && isTauriRuntime() && audioPath) {
        fallbackAttemptedRef.current = true;
        try {
          const loaded = await loadFallbackBlobUrl(audio);
          if (!loaded || audioRef.current !== audio) return;
          if (seekSeconds !== undefined && Number.isFinite(seekSeconds)) {
            audio.currentTime = seekSeconds;
            setPosition(seekSeconds);
          }
          await audio.play();
          setPlaying(true);
          setPlayError(null);
          return;
        } catch (fallbackError) {
          if (audioRef.current !== audio) return;
          setPlaying(false);
          setPlayError(`再生できませんでした: ${errorText(fallbackError)}`);
          return;
        }
      }
      setPlaying(false);
      setPlayError(`再生できませんでした: ${errorText(primaryError)}`);
    }
  }

  function toggle() {
    const audio = audioRef.current;
    if (!audio) return;
    if (audio.paused) {
      void startPlayback(audio);
    } else {
      audio.pause();
      setPlaying(false);
    }
  }

  function seek(event: MouseEvent<HTMLDivElement>) {
    const audio = audioRef.current;
    if (!audio || !duration) return;
    const rect = event.currentTarget.getBoundingClientRect();
    const targetTime = Math.max(
      0,
      Math.min(duration, ((event.clientX - rect.left) / rect.width) * duration),
    );
    if (audio.paused) {
      void startPlayback(audio, targetTime);
    } else {
      audio.currentTime = targetTime;
      setPosition(targetTime);
    }
  }

  const progress = duration ? position / duration : 0;
  const displayPeaks = peaks.length ? peaks : Array.from({ length: BARS }, () => 0.08);
  const barCount = displayPeaks.length || BARS;
  return (
    <div className="wave-player">
      <button
        type="button"
        className={`wave-play ${playing ? "playing" : ""}`}
        aria-label={playing ? "一時停止" : "再生"}
        onClick={toggle}
        disabled={!source}
      >
        {playing ? "❚❚" : "▶"}
      </button>
      <div
        className="wave-bars"
        role="slider"
        aria-label="再生位置"
        aria-valuemin={0}
        aria-valuemax={Math.round(duration)}
        aria-valuenow={Math.round(position)}
        onClick={seek}
      >
        {displayPeaks.map((peak, index) => (
          <span
            key={index}
            className={index / barCount < progress ? "played" : ""}
            style={{ height: `${Math.max(8, peak * 100)}%` }}
          />
        ))}
      </div>
      <span className="wave-time">
        {playing || position > 0 ? formatSeconds(position) : formatSeconds(duration || durationSeconds)}
      </span>
      {playError && (
        <span
          className="wave-error"
          title={playError}
          style={{ gridColumn: "1 / -1", color: "#e57373", fontSize: "12px" }}
        >
          {playError}
        </span>
      )}
    </div>
  );
}
