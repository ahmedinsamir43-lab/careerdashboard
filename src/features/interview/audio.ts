/**
 * Aufnahme für die lokale Spracherkennung (V4): Mikrofon → 16 kHz mono PCM16-WAV (Format, das
 * whisper.cpp erwartet). Die Aufnahme bleibt im Arbeitsspeicher und wird nur zur Transkription an
 * Rust übergeben; nichts wird gespeichert oder versendet.
 */
import { t } from "@/lib/i18n";

export const TARGET_RATE = 16_000;
/** Höchstdauer einer Aufnahme (Sekunden) – wie im Backend begrenzt */
export const MAX_SECONDS = 600;

/** Mittelwert-Downsampling (einfacher Tiefpass) auf die Zielrate */
export function downsample(input: Float32Array, fromRate: number, toRate = TARGET_RATE): Float32Array {
  if (fromRate === toRate) return input;
  if (fromRate < toRate) throw new Error(t("Abtastrate zu niedrig"));
  const ratio = fromRate / toRate;
  const out = new Float32Array(Math.floor(input.length / ratio));
  for (let i = 0; i < out.length; i++) {
    const start = Math.floor(i * ratio);
    const end = Math.min(input.length, Math.floor((i + 1) * ratio));
    let sum = 0;
    for (let j = start; j < end; j++) sum += input[j];
    out[i] = end > start ? sum / (end - start) : 0;
  }
  return out;
}

/** Kanäle zu mono mitteln */
export function toMono(channels: Float32Array[]): Float32Array {
  if (channels.length === 1) return channels[0];
  const out = new Float32Array(channels[0].length);
  for (const ch of channels) for (let i = 0; i < out.length; i++) out[i] += ch[i] / channels.length;
  return out;
}

/** PCM16-WAV (mono) aus Float-Samples [-1, 1] */
export function encodeWav(samples: Float32Array, sampleRate = TARGET_RATE): Uint8Array {
  const data = samples.length * 2;
  const buf = new ArrayBuffer(44 + data);
  const v = new DataView(buf);
  const str = (o: number, s: string) => [...s].forEach((c, i) => v.setUint8(o + i, c.charCodeAt(0)));
  str(0, "RIFF");
  v.setUint32(4, 36 + data, true);
  str(8, "WAVE");
  str(12, "fmt ");
  v.setUint32(16, 16, true);
  v.setUint16(20, 1, true); // PCM
  v.setUint16(22, 1, true); // mono
  v.setUint32(24, sampleRate, true);
  v.setUint32(28, sampleRate * 2, true);
  v.setUint16(32, 2, true);
  v.setUint16(34, 16, true);
  str(36, "data");
  v.setUint32(40, data, true);
  for (let i = 0; i < samples.length; i++) {
    const s = Math.max(-1, Math.min(1, samples[i]));
    v.setInt16(44 + i * 2, s < 0 ? s * 0x8000 : s * 0x7fff, true);
  }
  return new Uint8Array(buf);
}

export function toBase64(bytes: Uint8Array): string {
  let bin = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) bin += String.fromCharCode(...bytes.subarray(i, i + chunk));
  return btoa(bin);
}

export interface Recording {
  wav: Uint8Array;
  seconds: number;
}

/**
 * Startet eine Mikrofonaufnahme. `stop()` liefert die WAV-Daten; `cancel()` verwirft sie.
 * Nutzt MediaRecorder und dekodiert die Aufnahme anschließend über die Web-Audio-API.
 */
export async function startRecording(): Promise<{ stop: () => Promise<Recording>; cancel: () => void }> {
  if (!navigator.mediaDevices?.getUserMedia || typeof MediaRecorder === "undefined") throw new Error(t("Mikrofonaufnahme wird hier nicht unterstützt"));
  const stream = await navigator.mediaDevices.getUserMedia({ audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true } });
  const rec = new MediaRecorder(stream);
  const chunks: Blob[] = [];
  rec.ondataavailable = (e) => e.data.size > 0 && chunks.push(e.data);
  const release = () => stream.getTracks().forEach((tr) => tr.stop());
  const timer = setTimeout(() => rec.state === "recording" && rec.stop(), MAX_SECONDS * 1000);
  rec.start(1000);
  return {
    cancel: () => {
      clearTimeout(timer);
      if (rec.state !== "inactive") rec.stop();
      release();
    },
    stop: () =>
      new Promise<Recording>((resolve, reject) => {
        clearTimeout(timer);
        const finish = async () => {
          release();
          try {
            const blob = new Blob(chunks, { type: rec.mimeType });
            const ctx = new AudioContext();
            const audio = await ctx.decodeAudioData(await blob.arrayBuffer());
            void ctx.close();
            const mono = toMono(Array.from({ length: audio.numberOfChannels }, (_, i) => audio.getChannelData(i)));
            const samples = downsample(mono, audio.sampleRate);
            resolve({ wav: encodeWav(samples), seconds: samples.length / TARGET_RATE });
          } catch (e) {
            reject(e instanceof Error ? e : new Error(String(e)));
          }
        };
        if (rec.state === "inactive") void finish();
        else {
          rec.onstop = () => void finish();
          rec.stop();
        }
      }),
  };
}
