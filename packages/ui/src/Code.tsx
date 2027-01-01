import type { Code as Text } from '@rdata-viewer/engine';
import { Status } from './Status';
import { plural } from './words';

const NOTES: Record<Text['origin'], string> = {
  source: '',
  deparsed: 'written again from the file, which has no comments',
  partial: 'a part of it: the rest cannot be shown',
};

export function Code({ code: { text, origin }, size }: { code: Text; size: string }) {
  const lines = text.split('\n').length;
  const numbers = Array.from({ length: lines }, (_, i) => i + 1).join('\n');
  return (
    <>
      {/* biome-ignore lint/a11y/noNoninteractiveTabindex: for the keys that scroll. */}
      <div class="code" tabIndex={0}>
        <pre aria-hidden="true">{numbers}</pre>
        <pre>{text}</pre>
      </div>
      <Status count={plural(lines, 'line')} size={size}>
        <span class="status-note">{NOTES[origin]}</span>
      </Status>
    </>
  );
}
