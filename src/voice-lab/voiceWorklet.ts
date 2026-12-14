import { neutral, VoiceFilter, type Voice } from "../hub/voice";
import { VoiceMeter } from "./dspMetering";

declare const sampleRate: number;
declare class AudioWorkletProcessor {
  readonly port: MessagePort;
}

export class VoiceProcessor extends AudioWorkletProcessor {
  private readonly filter = new VoiceFilter(sampleRate);
  private readonly meter = new VoiceMeter(this.filter);
  private settings: Voice = neutral;
  private blocksSinceReport = 0;

  constructor() {
    super();
    this.port.onmessage = (event: MessageEvent<Voice>) => {
      this.settings = event.data;
    };
  }

  process(inputs: Float32Array[][], outputs: Float32Array[][]): boolean {
    const input = inputs[0]?.[0];
    const output = outputs[0]?.[0];
    if (input && output) {
      this.filter.process(input, output, this.settings);
      // Preview supplies an unprocessed input for the Original meter.
      this.meter.addBlock(inputs[1]?.[0] ?? input, output);
      this.blocksSinceReport += 1;
      if (this.blocksSinceReport >= 12) {
        this.blocksSinceReport = 0;
        this.port.postMessage(this.meter.report());
      }
    }
    return true;
  }
}
