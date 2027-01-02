import type { Answer, Values } from '@rdata-viewer/engine';
import { useLayoutEffect, useRef, useState } from 'preact/hooks';
import { ListFilter } from './ListFilter';
import { RangeFilter } from './RangeFilter';
import type { Rows } from './rows';
import { reasonOf } from './words';

interface Props {
  rows: Rows;
  column: number;
}

/** What the rows must hold in this column. */
export function Filters({ rows, column }: Props) {
  const { test } = rows.filterOf(column);
  const [find, onFind] = useState(test?.kind === 'contains' ? test.text : '');
  const shown = useValues(rows, column, find);
  if (!shown) return null;
  const { answer, found } = shown;
  if (!answer.ok) return <p class="menu-part menu-note">{reasonOf(answer.failure)}</p>;
  const { list, missing } = answer.value;
  if (!list) return <RangeFilter rows={rows} column={column} values={answer.value} />;
  return <ListFilter {...{ rows, column, list, missing, found, find, onFind }} />;
}

interface Found {
  answer: Answer<Values>;
  /** The text that its list contains. */
  found: string;
}

/** While the user types, only the last text is looked for. */
function useValues(rows: Rows, column: number, find: string): Found | undefined {
  const [shown, show] = useState<Found>();
  const wanted = useRef(find);
  const isAsking = useRef(false);
  useLayoutEffect(() => {
    wanted.current = find;
    async function ask() {
      if (isAsking.current) return;
      isAsking.current = true;
      let found: string;
      do {
        found = wanted.current;
        show({ answer: await rows.valuesOf(column, found), found });
      } while (found !== wanted.current);
      isAsking.current = false;
    }
    ask();
  }, [rows, column, find]);
  return shown;
}
