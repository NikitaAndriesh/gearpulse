import { VoiceProcessor } from "../voice-lab/voiceWorklet";
declare function registerProcessor(name: string, processor: typeof VoiceProcessor): void;

registerProcessor("gear-voice", VoiceProcessor);
