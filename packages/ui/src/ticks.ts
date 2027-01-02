import type { Filter, Listed } from '@rdata-viewer/engine';

type Text = Listed['text'];

/** Whether a value of the list is ticked. */
export function isKept({ test, keepsValues }: Filter, text: Text): boolean {
  if (!keepsValues) return false;
  if (test?.kind === 'oneOf') return test.values.includes(text) !== test.isExcluded;
  if (test?.kind !== 'contains') return true;
  return text !== null && lower(text).includes(lower(test.text));
}

/** The same ticks but one. `found` are the values that a text has kept. */
export function turned(filter: Filter, text: Text, found: Text[]): Filter {
  const { values, isExcluded } = ticksOf(filter, found);
  const others = values.filter((value) => value !== text);
  const isNew = others.length === values.length;
  const test = { kind: 'oneOf' as const, values: isNew ? [...values, text] : others, isExcluded };
  return { ...filter, test, keepsValues: true };
}

function ticksOf({ test, keepsValues }: Filter, found: Text[]) {
  if (!keepsValues) return { values: [], isExcluded: false };
  if (test?.kind === 'oneOf') return test;
  return test ? { values: found, isExcluded: false } : { values: [], isExcluded: true };
}

/** Ticks that keep all the values, or none, need no list. `all` is known when it is short. */
export function simplest(filter: Filter, all: Listed[] | undefined): Filter {
  const { test } = filter;
  if (test?.kind !== 'oneOf') return filter;
  const areAll = (isOn: boolean) =>
    test.values.length === 0
      ? test.isExcluded === isOn
      : all?.every(({ text }) => isKept(filter, text) === isOn);
  if (areAll(true)) return { ...filter, test: null };
  return areAll(false) ? { ...filter, test: null, keepsValues: false } : filter;
}

/** Letter by letter, as the engine and `tolower()`. */
export function lower(text: string): string {
  return Array.from(text, (letter) => Array.from(letter.toLowerCase())[0]).join('');
}
