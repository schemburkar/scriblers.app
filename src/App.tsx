import "./App.css";
import { useState } from "react";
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

function App() {
  const [searchOpen, setSearchOpen] = useState(false);
  return (
    <TabProvider>
      <ZoomProvider>
        <MenuBar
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
          <Tabs />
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
        <TabHandler />
      </ZoomProvider>
    </TabProvider>
  );
}

export default App;
