import moduleUrl from "./voiceProcessor.ts?worker&url";
import type { VoiceTelemetry } from "../voice-lab/dspMetering";
import { neutral, voiceBands, type Voice } from "./voice";

// No capture path is connected to speakers. A live sink must be an explicit virtual input.
export function virtualInputs(devices: MediaDeviceInfo[]): MediaDeviceInfo[] {
  return devices.filter(d => d.kind === "audiooutput" && !["default","communications",""].includes(d.deviceId)
    && /CABLE(?:-[A-D])? Input|VoiceMeeter (?:Aux |VAIO3 )?Input|Virtual Audio Cable/i.test(d.label));
}

export function peaking(context: BaseAudioContext, frequencies: number[]): BiquadFilterNode[] {
  return frequencies.map(frequency => {
    const node = context.createBiquadFilter();
    node.type = "peaking";
    node.frequency.value = frequency;
    node.Q.value = 1;
    return node;
  });
}

export function link(nodes: AudioNode[]): void {
  nodes.forEach((node, i) => {
    const next = nodes[i+1];
    if (next) node.connect(next);
  });
}

export function connectVoiceChain(input: GainNode, effect: AudioWorkletNode, initial: Voice): (v: Voice) => void {
  const context = input.context;
  const rolloff = context.createBiquadFilter();
  const bands = peaking(context, voiceBands(initial).map(([hz]) => hz));
  link([input, rolloff, ...bands, effect]);
  let initialized = false;
  function update(p: Voice): void {
    const now = context.currentTime;
    const set = (param: AudioParam, value: number): void => {
      if (initialized) param.setTargetAtTime(value, now, 0.01);
      else param.value = value;
    };
    set(input.gain, 10 ** (p.gain / 20));
    // Web Audio highpass at 0 Hz is an identity filter.
    rolloff.type = "highpass";
    set(rolloff.frequency, p.highpass);
    rolloff.Q.value = -3;
    voiceBands(p).forEach(([hz, q, gain], i) => {
      const node = bands[i];
      if (!node) return;
      node.Q.value = q;
      set(node.frequency, hz);
      set(node.gain, gain);
    });
    effect.port.postMessage(p);
    initialized = true;
  }
  update(initial);
  return update;
}

export async function connectVoice(
  context: BaseAudioContext, source: AudioNode, initial: Voice,
  onTelemetry?: (report: VoiceTelemetry) => void,
): Promise<(v: Voice) => void> {
  await context.audioWorklet.addModule(moduleUrl);
  const input = context.createGain();
  const effect = new AudioWorkletNode(context,"gear-voice",{outputChannelCount:[1]});
  if (onTelemetry) effect.port.onmessage = (event: MessageEvent<VoiceTelemetry>) => onTelemetry(event.data);
  const update = connectVoiceChain(input, effect, initial);
  source.connect(input);
  effect.connect(context.destination);
  return update;
}


// Exercise the bundled worklet without opening the microphone or playing sound.
export async function verifyVoiceGraph(): Promise<void> {
  const context = new OfflineAudioContext(1, 4800, 48000);
  const signal = context.createOscillator();
  signal.frequency.value = 440;
  await connectVoice(context, signal, {...neutral,limit:-12});
  signal.start();
  const rendered = await context.startRendering();
  const peak = Math.max(...rendered.getChannelData(0).subarray(2400));
  if (!(peak > 0.24 && peak < 0.26)) throw new Error("AudioWorklet limiter check failed");
}
