import type { Answer, Explorer, Failure } from '@rdata-viewer/engine';
import { render } from 'preact';
import { File, type FileInfo } from './File';
import { Session } from './session';

export type { FileInfo };

/** What the viewer asks the program that holds its page. */
export interface Host {
  /** Reads the file as it is now. */
  read(): Promise<Version>;
  /** Lets the user choose another program. */
  openWith?(): void;
}

/** One reading of the file. It is opened while the page says how large it is. */
export interface Version {
  file: FileInfo;
  opened: Promise<Answer<Explorer>>;
}

/** Shows one R file in a page, and the next versions of this file. */
export class Viewer {
  private file: FileInfo | undefined;
  private session: Session | undefined;
  private failure: Failure | undefined;
  private isReading = false;
  private hasChanged = false;
  /** Tells that the page was drawn. */
  private onDraw: (() => void) | undefined;

  constructor(
    private readonly page: HTMLElement,
    private readonly host: Host
  ) {}

  /** Shows the file as it is now. When it changes too often, some versions are not read. */
  async refresh(): Promise<void> {
    this.hasChanged = true;
    if (this.isReading) return;
    this.isReading = true;
    while (this.hasChanged) {
      this.hasChanged = false;
      await this.show(await this.host.read());
    }
    this.isReading = false;
  }

  /** What was on the screen stays there until the file is open. */
  private async show({ file, opened }: Version): Promise<void> {
    if (!this.session) {
      this.file = file;
      this.draw();
    }
    const answer = await opened;
    await this.menuClosed();
    if (answer.ok) {
      const session: Session = new Session(
        answer.value,
        file.name,
        // Until it is ready, the one before stays on the screen.
        () => session === this.session && this.draw()
      );
      // What stopped the last one would stop this one too.
      await session.start(this.session?.failure ? undefined : this.session);
      this.session?.close();
      this.session = session;
    }
    this.file = file;
    // When the file cannot be read, what was on the screen is kept for the next version.
    this.failure = answer.ok ? undefined : answer.failure;
    this.draw();
  }

  /** What is typed in a menu would go with the old version. */
  private async menuClosed(): Promise<void> {
    while (this.session?.hasMenu) {
      await new Promise<void>((resolve) => {
        this.onDraw = resolve;
      });
    }
  }

  private draw(): void {
    const { file, session, failure, host } = this;
    if (!file) return;
    const actions = { tryAgain: () => this.refresh(), openWith: host.openWith };
    render(<File file={file} session={session} failure={failure} actions={actions} />, this.page);
    this.onDraw?.();
  }
}
