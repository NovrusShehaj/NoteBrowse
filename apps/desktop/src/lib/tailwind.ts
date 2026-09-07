/**
 * The main-thread half of the Tailwind compile loop.
 *
 * It owns the worker, answers the worker's `@import` requests by asking the
 * Rust host (which validates the path), and hands the compiled CSS back to the
 * host to cache. The worker is started lazily: a vault with no
 * `_note.tailwind.css` never pays for it.
 */
import * as ipc from '@/ipc/commands';
import type {
  CompileResult,
  ImportRequest,
  WorkerInbound,
  WorkerOutbound,
} from '@/workers/tailwind.worker';

export interface CompileOutcome {
  css: string;
  ms: number;
}

export class TailwindCompiler {
  #worker: Worker | null = null;
  #pending = new Map<
    string,
    { resolve: (outcome: CompileOutcome) => void; reject: (error: Error) => void }
  >();
  #contexts = new Map<string, { vaultId: string; entryDir: string }>();
  #next = 1;

  #ensureWorker(): Worker {
    if (this.#worker) return this.#worker;
    const worker = new Worker(new URL('../workers/tailwind.worker.ts', import.meta.url), {
      type: 'module',
      name: 'notebrowse-tailwind',
    });
    worker.addEventListener('message', (event: MessageEvent<WorkerOutbound>) => {
      void this.#onMessage(event.data);
    });
    worker.addEventListener('error', (event) => {
      for (const [, waiter] of this.#pending) {
        waiter.reject(new Error(event.message || 'the Tailwind worker failed'));
      }
      this.#pending.clear();
    });
    this.#worker = worker;
    return worker;
  }

  async #onMessage(message: WorkerOutbound): Promise<void> {
    if (message.type === 'import-request') {
      await this.#answerImport(message);
      return;
    }
    const waiter = this.#pending.get(message.id);
    if (!waiter) return;
    this.#pending.delete(message.id);
    this.#contexts.delete(message.id);
    if (message.type === 'result') {
      waiter.resolve({ css: (message as CompileResult).css, ms: message.ms });
    } else {
      waiter.reject(new Error(message.message));
    }
  }

  async #answerImport(request: ImportRequest): Promise<void> {
    const context = this.#contexts.get(request.id);
    const reply = (ok: boolean, content: string, error?: string): void => {
      const message: WorkerInbound = {
        type: 'import-result',
        id: request.id,
        requestId: request.requestId,
        ok,
        content,
        ...(error === undefined ? {} : { error }),
      };
      this.#worker?.postMessage(message);
    };
    if (!context) {
      reply(false, '', 'no vault context for this compile');
      return;
    }
    try {
      const content = await ipc.readStyleImport(
        context.vaultId,
        context.entryDir,
        request.specifier,
      );
      reply(true, content);
    } catch (error) {
      reply(false, '', error instanceof Error ? error.message : String(error));
    }
  }

  compile(options: {
    vaultId: string;
    entryDir: string;
    entryCss: string;
    candidates: string[];
  }): Promise<CompileOutcome> {
    const worker = this.#ensureWorker();
    const id = `c${this.#next++}`;
    this.#contexts.set(id, { vaultId: options.vaultId, entryDir: options.entryDir });
    return new Promise<CompileOutcome>((resolve, reject) => {
      this.#pending.set(id, { resolve, reject });
      const message: WorkerInbound = {
        type: 'compile',
        id,
        entryCss: options.entryCss,
        candidates: options.candidates,
      };
      worker.postMessage(message);
    });
  }

  dispose(): void {
    this.#worker?.terminate();
    this.#worker = null;
    this.#pending.clear();
    this.#contexts.clear();
  }
}

export const tailwind = new TailwindCompiler();
