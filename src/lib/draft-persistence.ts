import { OpenFileStore, type OpenFile } from "./store";

export function createDraftPersistence() {
  const store = OpenFileStore();
  const pending = new Map<string, Partial<OpenFile>>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let writes = Promise.resolve();
  let writeError: unknown;

  function enqueue(operation: () => Promise<unknown>) {
    const write = writes.then(operation);
    writes = write.then(() => {}, (error) => {
      writeError = error;
      console.error("Could not persist tab", error);
    });
    return write;
  }

  function flush() {
    clearTimeout(timer);
    timer = undefined;
    const batch = [...pending];
    pending.clear();
    return enqueue(async () => {
      for (const [id, patch] of batch) {
        const file = await store.get(id);
        if (file) await store.set(id, { ...file, ...patch });
      }
    });
  }

  return {
    set: (id: string, file: OpenFile) => enqueue(() => store.set(id, file)),
    remove(id: string) {
      pending.delete(id);
      return enqueue(() => store.remove(id));
    },
    patch(id: string, patch: (file: OpenFile) => Partial<OpenFile>) {
      if (pending.size) void flush().catch(() => {});
      return enqueue(async () => {
        const file = await store.get(id);
        if (file) await store.set(id, { ...file, ...patch(file) });
      });
    },
    schedule(id: string, content: string, edited: boolean) {
      pending.set(id, { content, edited });
      timer ??= setTimeout(() => { void flush().catch(() => {}); }, 350);
    },
    async save() {
      do {
        await flush();
        if (writeError) throw writeError;
        await enqueue(() => store.save());
      } while (pending.size);
    },
  };
}
