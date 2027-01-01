import type { Question, Start } from './protocol';
import { serve } from './serve';

const answer = serve();
self.onmessage = ({ data }: MessageEvent<Start | Question>) => self.postMessage(answer(data));
