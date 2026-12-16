import type { ManagerSnapshot } from "../types";

export interface DesktopExtensionHost {
  rerender(): void;
  syncOverlay(): void;
}

export interface ExtensionUnreadTargetAccount {
  kind: "account";
  providerId: string;
  uuid: string;
}

export interface ExtensionUnreadTargetGroup {
  kind: "group";
  groupId: string;
}

export type ExtensionUnreadTarget = ExtensionUnreadTargetAccount | ExtensionUnreadTargetGroup;

export interface DesktopExtensionContext {
  snapshot: ManagerSnapshot;
  activeTab: string;
  searchQuery: string;
  splitLeftVisible?: boolean;
  splitRightVisible?: boolean;
  hasOverlayModal?: boolean;
  ensureSplitRightVisible?(): void;
  setActiveTab(tab: string): void;
  rerender(): void;
  syncOverlay(): void;
  closeHostModal(): Promise<void>;
  clearUnread?(target: ExtensionUnreadTarget): boolean;
  getUnreadCount?(target: ExtensionUnreadTarget): number;
  t(text: string, ...args: Array<string | number>): string;
  tHtml(text: string, ...args: Array<string | number>): string;
  escapeHtml(value: string): string;
  modalOverlayClass(): string;
  showToast(message: string): void;
}

export interface DesktopExtensionRailItem {
  html: string;
  hasAlert?: boolean;
}

export interface DesktopExtensionTab {
  id: string;
  label(ctx: DesktopExtensionContext): string;
  railLabel?(ctx: DesktopExtensionContext): string;
  railIconSvg?: string;
  railAriaLabel?(ctx: DesktopExtensionContext): string;
  renderRailItems?(ctx: DesktopExtensionContext): DesktopExtensionRailItem[];
  searchPlaceholder(ctx: DesktopExtensionContext): string;
  plusTitle(ctx: DesktopExtensionContext): string;
  hidesNativeWebview?: boolean;
  fullWidthStage?: boolean;
  onSelect?(ctx: DesktopExtensionContext): void;
  onDeselect?(ctx: DesktopExtensionContext): void;
  renderList(ctx: DesktopExtensionContext): string;
  renderStage(ctx: DesktopExtensionContext): string;
  renderSplitStage?(ctx: DesktopExtensionContext): string;
  onSplitActivate?(ctx: DesktopExtensionContext): void;
  onPlusClick(ctx: DesktopExtensionContext): void;
}

export interface DesktopExtensionCommandItem {
  label: string;
  tag: string;
  action: string;
  payload?: string;
}

export interface DesktopExtension {
  id: string;
  preservedInputIds?: string[];
  desktopTabs?: DesktopExtensionTab[];
  init?(host: DesktopExtensionHost): void;
  isModalOpen?(): boolean;
  closeModal?(): boolean;
  renderModal?(ctx: DesktopExtensionContext): string;
  renderSettingsSection?(ctx: DesktopExtensionContext): string;
  bindEvents?(ctx: DesktopExtensionContext): void;
  patchOnSnapshot?(prev: ManagerSnapshot, ctx: DesktopExtensionContext): boolean;
  isSourceFocused?(target: ExtensionUnreadTarget): boolean;
  refreshUnreadIndicators?(ctx: DesktopExtensionContext): void;
  commandPaletteItems?(
    ctx: DesktopExtensionContext,
    query: string
  ): DesktopExtensionCommandItem[];
  handleCommandAction?(
    action: string,
    payload: string,
    ctx: DesktopExtensionContext
  ): boolean | Promise<boolean>;
}

interface LocalExtensionModule {
  default?: DesktopExtension | DesktopExtension[];
  extensions?: DesktopExtension[];
}

const localModules = import.meta.glob<LocalExtensionModule>("./local/index.ts", {
  eager: true,
});

const loadedExtensions: DesktopExtension[] = [];
for (const mod of Object.values(localModules)) {
  if (Array.isArray(mod.extensions)) {
    loadedExtensions.push(...mod.extensions);
  }
  if (Array.isArray(mod.default)) {
    loadedExtensions.push(...mod.default);
  } else if (mod.default) {
    loadedExtensions.push(mod.default);
  }
}

export function getDesktopExtensions(): readonly DesktopExtension[] {
  return loadedExtensions;
}

export function hasProExtensions(): boolean {
  return loadedExtensions.length > 0;
}

export function getDesktopExtensionTabs(): DesktopExtensionTab[] {
  const tabs: DesktopExtensionTab[] = [];
  for (const ext of loadedExtensions) {
    if (ext.desktopTabs?.length) {
      tabs.push(...ext.desktopTabs);
    }
  }
  return tabs;
}

export function findDesktopExtensionTab(id: string): DesktopExtensionTab | undefined {
  for (const ext of loadedExtensions) {
    const found = ext.desktopTabs?.find((tab) => tab.id === id);
    if (found) return found;
  }
  return undefined;
}

export function hasActiveExtensionModal(): boolean {
  return loadedExtensions.some((ext) => Boolean(ext.isModalOpen?.()));
}

export function closeActiveExtensionModal(): boolean {
  let closed = false;
  for (const ext of loadedExtensions) {
    if (ext.closeModal?.()) {
      closed = true;
    }
  }
  return closed;
}

export function collectExtensionPreservedInputIds(): string[] {
  const ids: string[] = [];
  for (const ext of loadedExtensions) {
    if (ext.preservedInputIds?.length) {
      ids.push(...ext.preservedInputIds);
    }
  }
  return ids;
}
