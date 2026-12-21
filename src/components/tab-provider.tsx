import { OpenFileStore, SettingsStore, FileOrderStore } from "@/lib/store";
import { createDraftPersistence } from "@/lib/draft-persistence";
import { invoke } from "@tauri-apps/api/core";
import { listen, TauriEvent } from "@tauri-apps/api/event";
import { join, dirname } from "@tauri-apps/api/path";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { readTextFile, rename as renameFile } from "@tauri-apps/plugin-fs";
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";

type TabContextProps = {
  theme: string | undefined | "light" | "dark";
  tabs: Map<string, Tab>;
  currentId: string;
  newTab: () => string;
  openFile: (name: string, content: string, path: string) => void;
  selectTab: (id: string) => void;
  text: (
    id: string,
    text: string,
    reset?: true | undefined,
    edited?: true | undefined,
  ) => void;
  saveFile: (id: string, content: string) => Promise<unknown>;
  saveAsFile: (id: string, content: string, name: string, path: string) => Promise<unknown>;
  closeTab: (id: string, index?: number) => void;
  toggleTheme: () => void;
  duplicate: (id: string) => void;
  getActiveTab: () => ReturnType<typeof getActiveTab>;
  rename: (id: string, name: string) => void;
};

const TabContext = createContext<TabContextProps | null>(null);

export const useTabs = () => {
  const context = useContext(TabContext);
  if (!context) {
    throw new Error("useTabs must be used within a TabProvider.");
  }

  return context;
};

const getActiveTab = ({
  tabs,
  currentId,
}: {
  tabs: Map<string, Tab>;
  currentId: string;
}) => {
  const activeTab = tabs.get(currentId);
  if (!activeTab) return undefined;
  const { id, name, path, content, state } = activeTab;
  return { id, name, path, content, state };
};

export type Tab = {
  id: string;
  name: string;
  content: string | null;
  state?: "modified" | "new" | "saved" | "error";
  path?: string;
};
const getValues = async () => {
  const { keys, get } = OpenFileStore();
  const { get: getFileOrder, set: setFileOrder } = FileOrderStore();
  let tabOrder = await getFileOrder('order');


  const tabs = new Map<string, Tab>();
  const openFiles = await keys();
  console.log(openFiles);
  let id: string | null = await getFileOrder('selected');

  if (!tabOrder || tabOrder.length === 0) {
    tabOrder = openFiles;
    await setFileOrder("order", tabOrder);
  }


  for (let i = 0; i < tabOrder.length; i++) {
    const tabId = tabOrder[i];
    if (!openFiles.includes(tabId)) continue;

    const f = await get(tabId);
    if (!f) continue;
    const { name, path } = f;
    const edited = f.edited ?? !!f.content;
    tabs.set(tabId, {
      id: tabId,
      name,
      path,
      content: path && !edited ? null : (f.content ?? ""),
      state: !path ? "new" : edited ? "modified" : "saved",
    });

    if (id == null && i == 0) {
      id = tabId;
    }
  }
  return { id: id && tabs.has(id) ? id : tabs.keys().next().value, tabs };
};



export const TabProvider = ({ children }: React.ComponentProps<"div">) => {
  const [drafts] = useState(createDraftPersistence);
  const { set, remove } = drafts;
  const { get: getSettings, set: setSettings } = SettingsStore();
  const { get: getFileOrder, set: setFileOrder } = FileOrderStore();

  const [tabs, setTabs] = useState<Map<string, Tab>>(new Map<string, Tab>());
  const [currentId, setCurrentId] = useState("");
  const [theme, setTheme] = useState<string>();
  const loading = useRef(new Map<string, Promise<void>>());

  const _newTab = useCallback(async (id: string) => {
    const tab: Tab = {
      name: "Untitled",
      content: "",
      id,
      state: "new",
    };
    setTabs((prev) => {
      const newTabs = new Map(prev);
      newTabs.set(tab.id, tab);
      return newTabs;
    });

    setTabs((prev) => {
      setCurrentId(tab.id);
      setFileOrder('selected', tab.id);
      return prev;
    });

    set(tab.id, { name: tab.name });

    setFileOrder('order', [...(await getFileOrder('order') || []), tab.id]);
  }, []);

  const newTab = useCallback(() => {
    const id = crypto.randomUUID();
    void _newTab(id);
    return id;
  }, [_newTab]);

  const openFile = useCallback(
    async (name: string, content: string, path: string) => {
      const tab: Tab = {
        name,
        content,
        path,
        id: crypto.randomUUID(),
        state: "saved",
      };
      setTabs((prev) => {
        const newTabs = new Map(prev);
        newTabs.set(tab.id, tab);
        return newTabs;
      });

      setTabs((prev) => {
        setCurrentId(tab.id);
        setFileOrder('selected', tab.id);

        return prev;
      });
      set(tab.id, { name, path });
      setFileOrder('order', [...(await getFileOrder('order') || []), tab.id]);

    },
    [],
  );

  const selectTab = useCallback((id: string) => {
    setCurrentId(id);
    setFileOrder('selected', id);

  }, []);

  const closeTab = useCallback(async (id: string, index?: number) => {
    setTabs((prevTabs) => {
      const newTabs = new Map(prevTabs);
      newTabs.delete(id);

      setCurrentId((prevCurrent) => {
        if (prevCurrent !== id) return prevCurrent;
        const keys = Array.from(newTabs.keys());
        if (newTabs.size == 0) {
          setFileOrder('selected', '');
          return ""; // effect should handle current change
        } else {
          if (!index) {
            index = Array.from(prevTabs.keys()).findIndex((a) => a === id);
            if (index === -1)
              throw new Error("Ivalid opeation: Index out of bounds");
          }
          const val = keys[index] || keys[index - 1];
          setFileOrder('selected', val);
          return val;

        }

      });

      return newTabs;
    });
    remove(id);

    setFileOrder('order', [...(await getFileOrder('order') || []).filter(a => a !== id)]);

  }, []);

  const text = useCallback(
    (
      id: string,
      txt: string,
      reset?: true | undefined,
      edited?: true | undefined,
    ) => {
      setTabs((prevTabs) => {
        const newTabs = new Map(prevTabs);
        const t = prevTabs.get(id);
        if (!t) return newTabs;

        newTabs.set(id, {
          ...t,
          content: txt,
          state: reset
            ? "saved"
            : edited
              ? t.state == "new"
                ? "new"
                : "modified"
              : t.state,
        });
        return newTabs;
      });

      drafts.schedule(id, reset ? "" : txt, !reset);
    },
    [drafts],
  );

  const markSaved = useCallback(
    (id: string, content: string, destination?: { name: string; path: string }) => {
      setTabs((prevTabs) => {
        const t = prevTabs.get(id);
        if (!t) return prevTabs;
        return new Map(prevTabs).set(id, {
          ...t,
          ...destination,
          state: t.content === content ? "saved" : "modified",
        });
      });
      return drafts.patch(id, (file) => ({
        ...destination,
        ...(!file.edited || file.content === content ? { content: "", edited: false } : {}),
      }));
    },
    [drafts],
  );
  const saveFile = useCallback((id: string, content: string) => markSaved(id, content), [markSaved]);
  const saveAsFile = useCallback(
    (id: string, content: string, name: string, path: string) => markSaved(id, content, { name, path }),
    [markSaved],
  );

  const toggleTheme = useCallback(async () => {
    const nextTheme = theme === "dark" ? "light" : "dark";

    setTheme(nextTheme);
    await setSettings("theme", nextTheme);
  }, [theme]);

  const duplicate = async (id: string) => {
    const source = tabs.get(id);
    if (!source) return;
    const tab = { ...source, id: crypto.randomUUID() };

    setTabs((prev) => {
      const newTabs = new Map(prev);
      newTabs.set(tab.id, tab);
      return newTabs;
    });

    setCurrentId(tab.id);
    set(tab.id, {
      name: tab.name,
      path: tab.path,
      content: tab.state == "saved" ? "" : (tab.content ?? undefined),
      edited: tab.state === "modified",
    });

    setFileOrder('order', [...(await getFileOrder('order') || []), tab.id]);
    setFileOrder('selected', tab.id);

  };

  const rename = async (id: string, name: string) => {
    const existingTab = tabs.get(id);
    if (!existingTab) return;

    if (!existingTab.path) {
      setTabs((prev) => {
        const draft = prev.get(id);
        if (!draft || draft.path) return prev;
        return new Map(prev).set(id, { ...draft, name });
      });
      await drafts.patch(id, () => ({ name }));
      return;
    }

    var newPath = await join(await dirname(existingTab.path), name);

    const res = await invoke<boolean>("allow_new_path", { path: newPath });

    console.log({ res });

    if (!res) {
      alert("error" + res);
      return;
    }

    await renameFile(existingTab.path, newPath);
    setTabs((prev) => {
      const tab = prev.get(id);
      return tab ? new Map(prev).set(id, { ...tab, name, path: newPath }) : prev;
    });
    await drafts.patch(id, () => ({ name, path: newPath }));
  };

  const _getActiveTab = useCallback(() => {
    return getActiveTab({ tabs, currentId });
  }, [tabs, currentId]);

  useEffect(() => {
    const window = getCurrentWindow();
    let readyToClose = false;
    let saving = false;
    const unlisten = window.onCloseRequested(async (event) => {
      if (readyToClose) return;
      event.preventDefault();
      if (saving) return;
      saving = true;
      try {
        await drafts.save();
        readyToClose = true;
        await window.close();
      } catch (error) {
        readyToClose = false;
        console.error("Could not save drafts before closing", error);
        alert("Scriblers could not save the open tabs. The window is still open.");
      } finally {
        saving = false;
      }
    });
    return () => { void unlisten.then((stop) => stop()); };
  }, [drafts]);

  const [restored, setRestored] = useState(false);
  useEffect(() => {
    let cancelled = false;
    void getValues().then(({ id, tabs: restoredTabs }) => {
      if (cancelled) return;
      setTabs((openTabs) => new Map([...restoredTabs, ...openTabs]));
      setCurrentId((current) => current || id || "");
    }).catch((error) => console.error("Could not restore open tabs", error)).finally(() => {
      if (!cancelled) setRestored(true);
    });
    return () => { cancelled = true; };
  }, []);

  useEffect(() => {
    if (restored && !tabs.size) newTab();
  }, [restored, tabs.size, newTab]);

  const active = tabs.get(currentId);
  useEffect(() => {
    if (!active?.path || active.content !== null || active.state === "error") return;
    const { id, path } = active;
    if (loading.current.has(id)) return;

    function updateLoadedTab(content: string | null) {
      setTabs((previous) => {
        const tab = previous.get(id);
        if (!tab || tab.path !== path || tab.content !== null) return previous;
        return new Map(previous).set(id, { ...tab, content, state: content === null ? "error" : "saved" });
      });
    }

    const request = readTextFile(path)
      .then(updateLoadedTab)
      .catch((error) => {
        console.error("Could not load tab", error);
        updateLoadedTab(null);
      })
      .finally(() => {
        loading.current.delete(id);
      });
    loading.current.set(id, request);
  }, [active]);

  // 2. Initialize theme
  useEffect(() => {
    const initTheme = async () => {
      const theme = await getSettings("theme");
      setTheme(theme || "");
    };

    initTheme();
  }, []);

  // 3. Apply theme to DOM
  useEffect(() => {
    if (theme) {
      document.documentElement.classList.toggle("dark", theme === "dark");
    }
  }, [theme]);

  // 4. Handle CLI file argument on mount
  useEffect(() => {
    const handleCliFile = async () => {
      try {
        const file = await invoke<string>("get_cli_arg");
        if (file) {
          const content = await readTextFile(file);
          const name = file.split(/[\\/]/).pop()!;
          openFile(name, content, file);
        }
      } catch (e) {
        console.error('Failed to open CLI file:', e);
        alert(JSON.stringify(e));
      }
    };

    handleCliFile();
  }, [openFile]);


  // 5. Listen for new file open events
  useEffect(() => {
    let unlistenFn: (() => void) | null = null;

    const setupListener = async () => {
      unlistenFn = await listen<string>('new-file-open', async (event) => {
        try {
          const content = await readTextFile(event.payload);
          const name = event.payload.split(/[\\/]/).pop()!;
          console.log('Opening new file in existing instance:', event.payload);
          openFile(name, content, event.payload);
        } catch (e) {
          console.error('Failed to open file:', e);
        }
      });
    };

    setupListener();

    return () => {
      unlistenFn?.();
    };
  }, [openFile]);


  // 6. Listen for drag-drop events
  useEffect(() => {
    const unlistenFn = listen<{ paths: string[] }>(TauriEvent.DRAG_DROP, async (event) => {
      const files = event.payload.paths;
      console.log("Dropped files:", files);
      document.documentElement.classList.toggle("file-view", false);

      if (files?.length > 0) {
        for (const file of files) {
          try {
            const content = await readTextFile(file);
            const name = file.split(/[\\/]/).pop()!;
            openFile(name, content, file);
          } catch (e) {
            console.error(`Failed to open file ${file}:`, e);
          }
        }
      }
    });

    const unlistenFnStart = listen<{ paths: string[] }>(TauriEvent.DRAG_OVER, async () => {
      document.documentElement.classList.toggle("file-view", true);
    });
    const unlistenFnEnd = listen<{ paths: string[] }>(TauriEvent.DRAG_LEAVE, async () => {
      document.documentElement.classList.toggle("file-view", false);
    });

    const pr = Promise.all([unlistenFn, unlistenFnStart, unlistenFnEnd]);

    return () => {
      pr.then(([fn1, fn2, fn3]) => {
        fn1();
        fn2();
        fn3();
      })

    };
  }, [openFile]);


  const contextValue = useMemo<TabContextProps>(
    () => ({
      tabs,
      theme,
      newTab,
      currentId,
      openFile,
      selectTab,
      text,
      closeTab,
      saveFile,
      saveAsFile,
      toggleTheme,
      duplicate,
      getActiveTab: _getActiveTab,
      rename,
    }),
    [
      tabs,
      newTab,
      currentId,
      openFile,
      selectTab,
      text,
      close,
      saveFile,
      saveAsFile,
      toggleTheme,
      duplicate,
      _getActiveTab,
      rename,
    ],
  );

  return (
    <TabContext.Provider value={contextValue}>{children}</TabContext.Provider>
  );
};
