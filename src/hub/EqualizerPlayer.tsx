import { useEffect, useRef, useState, type ReactNode } from "react";
import { Play, Square } from "lucide-react";
import { link, peaking } from "./audioGraph";
import { useHubLocale } from "./i18n";
import type { Notify } from "./types";

export function EqualizerPlayer({frequencies, gains, notify}: {
  frequencies: number[]; gains: number[]; notify: Notify;
}): ReactNode {
  const ru = useHubLocale() === "ru";
  const [flat, setFlat] = useState(false);
  const [playing, setPlaying] = useState(false);
  const [name, setName] = useState("");
  const player = useRef<HTMLAudioElement>(null);
  const graph = useRef<{context: AudioContext; bands: BiquadFilterNode[]}>();
  const file = useRef("");
  useEffect(() => {
    const audio = player.current;
    return () => {
      audio?.pause();
      if (file.current) URL.revokeObjectURL(file.current);
      void graph.current?.context.close();
    };
  },[]);
  useEffect(() => {
    graph.current?.bands.forEach((node, i) => {
      node.gain.setTargetAtTime(flat ? 0 : gains[i] ?? 0, node.context.currentTime,0.01);
    });
  },[gains,flat,playing]);
  async function play(): Promise<void> {
    const audio = player.current;
    if (!audio) return;
    if (playing) { audio.pause(); return; }
    try {
      if (!graph.current) {
        const context = new AudioContext();
        const bands = peaking(context,frequencies);
        const volume = context.createGain();
        volume.gain.value = 0.25;
        link([context.createMediaElementSource(audio),volume,...bands,context.destination]);
        graph.current = {context,bands};
      }
      await graph.current.context.resume();
      await audio.play();
    } catch {notify("error",ru ? "Не удалось воспроизвести файл" : "Could not play file");}
  }
  return <div className="eq-player">
    <audio ref={player} onPlay={() => setPlaying(true)} onPause={() => setPlaying(false)} onEnded={() => setPlaying(false)} />
    <label className="om-btn is-sm">{ru ? "Аудиофайл" : "Open audio"}
      <input type="file" accept="audio/*" onChange={event => {
        const selected = event.currentTarget.files?.[0];
        if (!selected || !player.current) return;
        player.current.pause();
        if (file.current) URL.revokeObjectURL(file.current);
        player.current.src = file.current = URL.createObjectURL(selected);
        setName(selected.name);
      }}/>
    </label>
    <button className="om-btn is-sm" aria-label={playing ? (ru ? "Пауза" : "Pause") : (ru ? "Слушать" : "Play")}
      disabled={!name} onClick={() => void play()}>{playing ? <Square size={13}/> : <Play size={13}/>}</button>
    <button className={"hub-choice"+(!flat?" is-active":"")} aria-pressed={!flat} onClick={() => setFlat(!flat)}>
      {flat ? (ru ? "Оригинал" : "Original") : (ru ? "С EQ" : "EQ on")}
    </button>
    <span className="hub-control-hint">{name || (ru ? "Сравните звучание файла в GearPulse" : "Compare a local track with and without EQ")}</span>
  </div>;
}
