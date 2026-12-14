import { VoiceProcessor } from "./voiceWorklet";
declare function registerProcessor(name: string, processor: typeof VoiceProcessor): void;

registerProcessor("gear-voice-lab", VoiceProcessor);
