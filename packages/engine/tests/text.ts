import type { Answer, Element, Explorer, Shown } from '../src';

/** An object in fixtures/texts, whose format is in fixtures/README.md. */
interface Text {
  length?: number;
  children?: [name: string, text: Text][] | null;
}

export function unwrap<T>(answer: Answer<T>): T {
  if (!answer.ok) throw new Error(answer.failure.message);
  return answer.value;
}

/**
 * Writes a whole file like its text, to compare them. `expected` is only there
 * for what R does not say.
 */
export async function textOf(explorer: Explorer, expected: unknown): Promise<unknown> {
  return children(explorer, unwrap(await explorer.objects()), expected as Text['children']);
}

function children(explorer: Explorer, elements: Element[], expected: Text['children']) {
  return Promise.all(
    elements.map(async (element, i) => {
      const name = word(element.name);
      return [name, await node(explorer, element, expected?.[i]?.[1] ?? {})];
    })
  );
}

async function node(explorer: Explorer, element: Element, expected: Text): Promise<object> {
  if (Object.keys(expected).length === 0) return {};
  const { path } = element;
  const code = await explorer.code(path);
  const elements = unwrap(await explorer.children(path, 0, element.children));
  return {
    class: element.class,
    type: element.typeOf,
    dim: element.dim ?? undefined,
    length: expected.length === undefined ? undefined : element.length,
    code: code.ok ? code.value.text : undefined,
    table: element.isTable ? await table(explorer, path) : undefined,
    children: await below(),
  };

  /** Nothing when there is nothing, `null` for an environment that holds itself. */
  async function below() {
    if (expected.children === null) return null;
    return elements.length > 0 ? children(explorer, elements, expected.children) : undefined;
  }
}

async function table(explorer: Explorer, path: string): Promise<object> {
  const size = unwrap(await explorer.table(path));
  const headers = unwrap(await explorer.columns(path, 0, size.columns));
  const rows = unwrap(await explorer.rows(path, 0, size.rows, 0, size.columns));
  return {
    rows: rows.map((row) => word(row.name)),
    names: headers.map((column) => word(column.name)),
    columns: headers.map((_, i) => rows.map((row) => word(row.cells[i]))),
  };
}

/** R says nothing for missing strings. */
function word(shown: Shown | undefined): string | null {
  if (!shown) throw new Error('a cell is not there');
  return shown.state === 'missing' && shown.text === '<NA>' ? null : shown.text;
}
