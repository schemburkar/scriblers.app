import {
  CircleSmallIcon,
  CopyIcon,
  FileEdit,
  FolderPlusIcon,
  FolderIcon,
  RefreshCwIcon,
  SaveAll,
  SaveIcon,
  SquareSquareIcon,
  XIcon,
  XSquareIcon,
} from "lucide-react";
import {
  SidebarMenuBadge,
  SidebarMenuButton,
  SidebarMenuItem,
} from "./sidebar";
import { Tab, useTabs } from "./tab-provider";
import { Button } from "./ui/button";
import { cn } from "@/lib/utils";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuLabel,
  ContextMenuSeparator,
  ContextMenuSub,
  ContextMenuSubContent,
  ContextMenuSubTrigger,
  ContextMenuTrigger,
} from "./ui/context-menu";
import { MenubarShortcut } from "./ui/menubar";
import { useEvents } from "@/lib/events";
import { Dialog, DialogTrigger } from "./ui/dialog";
import { RenameTabDialog } from "./rename-dialog";
import { Tooltip, TooltipContent, TooltipTrigger } from "./ui/tooltip";
import { groupColors, type TabGroup } from "@/lib/tab-groups";
import { TabFileIcon } from "./tab-file-icon";

export const FileTab = ({ item, group, groups, onMove, onCreateGroup }: {
  item: Tab;
  group?: TabGroup;
  groups: TabGroup[];
  onMove: (groupId?: string) => void;
  onCreateGroup: () => void;
}) => {
  const { currentId, selectTab, closeTab, duplicate, rename } = useTabs();
  const { onSaveFile, reloadFile, copyPath, copyName } = useEvents()!;

  if (!currentId) return null;

  const selected = currentId === item.id;
  return (
    <Tooltip delayDuration={800}>
      <ContextMenu>
        <ContextMenuTrigger>
          <TooltipContent className="bg-background text-foreground border border-border shadow" side="right" sideOffset={5}>
            <div className="flex flex-col gap-1">
              <pre>{item.name}</pre>
              <pre>{item.path}</pre>
              <span className="flex gap-1 items-center">
                {item.state == "modified" ? (
                  <CircleSmallIcon className="fill-amber-300  stroke-1 stroke-amber-500 size-3 inline" />
                ) : item.state == "new" ? (
                  <CircleSmallIcon className="fill-lime-300 stroke-1 stroke-lime-600 size-3 inline" />
                ) : <CircleSmallIcon className="stroke-accent stroke-1 fill-accent-foreground size-3 inline" />}
                {item.state == "modified" ? "Edited" : item.state === "new" ? "New" : "Saved"}
              </span>
            </div>
          </TooltipContent>
          <TooltipTrigger asChild>

            <SidebarMenuItem aria-label={item.name}
              onClick={() => selectTab(item.id)}
              data-is-selected={item.id === currentId}
              className={cn(
                " border border-transparent rounded flex hover:[&_.badge]:hidden focus-within:[&_.badge]:hidden hover:[&_.close]:bg-accent focus-within:[&_.close]:bg-accent not-hover:not-focus-within:[&_.close]:hidden  hover:bg-accent/90",
                item.id === currentId ? " border-border bg-accent" : "",
              )}
            >
              <SidebarMenuButton className="text-xs rounded px-1! group-data-[collapsible=icon]:whitespace-nowrap group-data-[collapsible=icon]:overflow-hidden group-data-[collapsible=icon]:truncate">
                <TabFileIcon name={item.name} color={group?.color} />
                <span className="mr-2">{item.name}</span>
              </SidebarMenuButton>
              <SidebarMenuBadge className="badge">
                {item.state == "modified" ? (
                  <CircleSmallIcon className="fill-amber-300 stroke-0 size-4" />
                ) : item.state == "new" ? (
                  <CircleSmallIcon className="fill-lime-300 stroke-0 size-4" />
                ) : null}
              </SidebarMenuBadge>
              <SidebarMenuBadge
                className="close pointer-events-auto "
                title={`Close ${item.name}`}
              >
                <Button
                  className="size-4 cursor-pointer rounded-sm [&_svg]:stroke-accent-foreground/50 hover:[&_svg]:stroke-destructive"
                  variant={"ghost"}
                  onClick={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    closeTab(item.id);
                  }}
                >
                  <XIcon className="ml-1.5" />
                </Button>
              </SidebarMenuBadge>
            </SidebarMenuItem>
          </TooltipTrigger>
        </ContextMenuTrigger>
        <Dialog>
          <ContextMenuContent className="**:text-xs">
            <ContextMenuLabel>{item.name}</ContextMenuLabel>
            <ContextMenuItem onClick={() => onSaveFile()}>
              <SaveIcon /> Save <MenubarShortcut>Ctrl + S</MenubarShortcut>
            </ContextMenuItem>
            <ContextMenuItem onClick={() => onSaveFile(true)}>
              <SaveAll /> Save As{" "}
              <MenubarShortcut>Ctrl + Shift + S</MenubarShortcut>
            </ContextMenuItem>
            <ContextMenuSeparator />
            <ContextMenuSub>
              <ContextMenuSubTrigger>Move to Group</ContextMenuSubTrigger>
              <ContextMenuSubContent>
                <ContextMenuItem onSelect={onCreateGroup}>
                  <FolderPlusIcon /> New Group…
                </ContextMenuItem>
                {groups.filter(({ id }) => id !== group?.id).map((destination) => (
                  <ContextMenuItem key={destination.id} onSelect={() => onMove(destination.id)}>
                    <FolderIcon className={cn("fill-current", groupColors[destination.color])} />
                    <span>{destination.name}</span>
                  </ContextMenuItem>
                ))}
              </ContextMenuSubContent>
            </ContextMenuSub>
            {group && <ContextMenuItem onSelect={() => onMove()}>Remove from Group</ContextMenuItem>}
            <ContextMenuSeparator />
            <DialogTrigger asChild>
              <ContextMenuItem>
                <FileEdit /> {item.path ? "Rename File" : "Rename Tab"}
              </ContextMenuItem>
            </DialogTrigger>
            <ContextMenuItem disabled={!item.path} onClick={reloadFile}>
              <RefreshCwIcon /> Reload
            </ContextMenuItem>
            <ContextMenuItem onClick={() => duplicate(currentId!)}>
              <SquareSquareIcon /> Duplicate
            </ContextMenuItem>
            <ContextMenuSeparator />

            <ContextMenuItem disabled={!item.path} onClick={copyPath}>
              <CopyIcon /> Copy Path
            </ContextMenuItem>
            <ContextMenuItem disabled={!item.path} onClick={copyName}>
              <CopyIcon /> Copy File Name
            </ContextMenuItem>
            <ContextMenuSeparator />
            <ContextMenuItem onClick={() => closeTab(currentId!)}>
              <XSquareIcon /> Close{" "}
              {selected ? (
                <>
                  {" this tab"} <MenubarShortcut>Ctrl + W</MenubarShortcut>
                </>
              ) : null}
            </ContextMenuItem>
          </ContextMenuContent>
          <RenameTabDialog name={item.name} hasPath={!!item.path} onSubmit={(n) => rename(item.id, n)} />
        </Dialog>
      </ContextMenu>
    </Tooltip>
  );
};
