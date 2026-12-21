import { OpenFileStore, type OpenFile } from "./store";

export function createDraftPersistence() {
  const store = OpenFileStore();
  const pending = new Map<string, Partial<OpenFile>>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let writes = Promise.resolve();

  function enqueue(operation: () => Promise<unknown>) {
    const write = writes.then(operation);
    writes = write.then(() => {}, (error) => console.error("Could not persist tab", error));
    return write;
  }

  function flush() {
    clearTimeout(timer);
    timer = undefined;
    return enqueue(async () => {
      for (const [id, patch] of [...pending]) {
        if (pending.get(id) !== patch) continue;
        const file = await store.get(id);
        if (file) await store.set(id, { ...file, ...patch });
        if (pending.get(id) === patch) pending.delete(id);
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
      return enqueue(async () => {
        const file = await store.get(id);
        if (!file) return;
        const draft = pending.get(id);
        const current = { ...file, ...draft };
        await store.set(id, { ...current, ...patch(current) });
        if (pending.get(id) === draft) pending.delete(id);
      });
    },
    schedule(id: string, content: string, edited: boolean) {
      pending.set(id, { content, edited });
      timer ??= setTimeout(() => { void flush().catch(() => {}); }, 350);
    },
    async save() {
      do {
        await flush();
        await enqueue(() => store.save());
      } while (pending.size);
    },
  };
}
