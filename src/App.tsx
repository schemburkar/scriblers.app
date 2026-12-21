import "./App.css";
import { useEffect, useState } from "react";
import { TabSearch } from "./components/tab-search";
import { Tabs } from "./components/tabs";
import { TabProvider } from "./components/tab-provider";
import { ZoomProvider } from "./components/zoom-provider";
import { MenuBar } from "./components/menu-bar";
import { TitleBarButtons } from "./components/title-bar-buttons";
import { Text } from "./components/text";
import { TabHandler } from "./components/tab-dialog";
import { Updater } from "./components/updater";
import { FilesIcon } from "lucide-react";
import type { SidebarEntry } from "./lib/tab-groups";

function App() {
  const [searchOpen, setSearchOpen] = useState(false);
  const [newGroupRequest, setNewGroupRequest] = useState(0);
  const [tabLayout, setTabLayout] = useState<SidebarEntry[] | null>(null);
  const [showDragHandles, setShowDragHandles] = useState(
    () => localStorage.getItem("showDragHandles") !== "false",
  );

  useEffect(() => {
    localStorage.setItem("showDragHandles", String(showDragHandles));
  }, [showDragHandles]);

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (event.ctrlKey && event.shiftKey && !event.altKey && !event.metaKey && event.code === "KeyH") {
        event.preventDefault();
        if (!event.repeat) setShowDragHandles((visible) => !visible);
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  return (
    <TabProvider>
      <ZoomProvider>
        <MenuBar
          showDragHandles={showDragHandles}
          onShowDragHandlesChange={setShowDragHandles}
          onNewGroup={() => setNewGroupRequest((request) => request + 1)}
          onSearchTabs={() => setSearchOpen(true)}
          title={
            <>
              <img className="size-6" src="/Square71x71Logo.png" />
              <span className="text-xs py-1 font-medium  text-foreground/70">
                Scriblers
              </span>
            </>
          }
          header={<Updater />}
        >
          <TitleBarButtons />
        </MenuBar>
        <main className="flex app h-[calc(100lvh-1.9rem)]">
          <Tabs newGroupRequest={newGroupRequest} showDragHandles={showDragHandles} layout={tabLayout} onLayoutChange={setTabLayout} />
          <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
            <Text />
          </div>
          <TabSearch open={searchOpen} onOpenChange={setSearchOpen} />
        </main>
        <div className="absolute top-0 bg-accent/90 not-file-view:hidden flex h-dvh w-dvw justify-center items-center">
          <div className="flex flex-col items-center gap-1">
            <FilesIcon /> Drop files here to open/view
          </div>
        </div>
        <TabHandler layout={tabLayout} />
      </ZoomProvider>
    </TabProvider>
  );
}

export default App;
