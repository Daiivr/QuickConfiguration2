import {
  commands,
  ManagedMod,
  ModProfileCatalog,
  Profile,
} from "@/commands/bindings";
import { confirmModal, openModal } from "@/hooks/useModal";
import { open } from "@tauri-apps/plugin-dialog";
import { updateModsStore } from "@/stores/mods";
import { useResourceListStore } from "@/stores/resourceList";
import ModOrderTab from "@/views/mods/tabs/modOrder/ModOrderTab";
import { mergeModOrder } from "@/views/mods/tabs/modOrder/mergeModOrder";
import {
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { create } from "zustand";
import { vi } from "vitest";

const game: Profile = {
  key: "fixture",
  title: "Test",
  installationPath: "Game",
  modsPath: "Mods",
  iniPath: "Ini",
  iniPrefix: "Fallout76",
  executableName: "Fallout76.exe",
  execParameters: "",
  launcherURL: "",
  gameEdition: "Steam",
  launchOption: "OpenURL",
};
const library: ManagedMod[] = ["Alpha", "Bravo", "Charlie"].map((title, i) => ({
  key: title,
  title,
  enabled: i !== 1,
  options: { rootFolder: "Data" },
  folderName: title,
  version: "",
  url: "",
  notes: "",
}));
const setMods = vi.fn();
const stubStore = {
  mods: library,
  state: [],
  enabled: true,
  setMods,
  isDeploymentNecessary: () => false,
};
const useTestMods = create(() => ({
  ...stubStore,
  enableMod: (key: string) => setEnabled(key, true),
  disableMod: (key: string) => setEnabled(key, false),
}));
function setEnabled(key: string, enabled: boolean) {
  useTestMods.setState(({ mods }) => ({
    mods: mods.map((mod) => (mod.key === key ? { ...mod, enabled } : mod)),
  }));
}
const catalog: ModProfileCatalog = {
  version: 1,
  active: "a",
  profiles: [
    {
      id: "a",
      name: "Gameplay",
      enabled: true,
      selected: { Alpha: "Alpha", Charlie: "Charlie" },
    },
    { id: "b", name: "Graphics", enabled: true, selected: { Bravo: "Bravo" } },
  ],
};
vi.mock("@/commands/bindings", () => ({
  commands: {
    editModProfiles: vi.fn(),
    activateModProfile: vi.fn(),
    updateModFromFile: vi.fn(),
  },
}));
vi.mock("@/stores/profiles", () => ({
  useProfilesStore: Object.assign(() => game, {
    getState: () => ({ getSelectedProfile: () => game }),
  }),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@tauri-apps/api/path", () => ({
  basename: async (path: string) => path.split("/").at(-1),
}));
vi.mock("@/stores/mods", () => ({
  useModsStore: (selector: (data: typeof stubStore) => unknown) =>
    useTestMods(selector),
  updateModsStore: vi.fn(),
  modsStoreSync: { flushSave: vi.fn(), getSaveState: () => ({ error: null }) },
}));
vi.mock("@/stores/settings", () => ({
  useSettingsStore: Object.assign(() => false, {
    getState: () => ({ modManager: {}, bypassIniReadonly: true }),
  }),
}));
vi.mock("@/stores/resourceList", () => {
  const setResources = vi.fn();
  return {
    useResourceListStore: { getState: () => ({ setResources }) },
    resourceListStoreSync: {
      flushSave: vi.fn(),
      getSaveState: () => ({ error: null }),
      cancelSave: vi.fn(),
    },
  };
});
vi.mock("@/hooks/useModal", () => ({
  confirmModal: vi.fn(),
  openModal: vi.fn(),
  errorModal: vi.fn(),
  loadingModal: () => ({ open: vi.fn(), close: vi.fn() }),
}));
vi.mock("react-i18next", () => ({
  useTranslation: () => ({
    t: (key: string, opts?: { name: string }) =>
      opts ? key + " " + opts.name : key,
  }),
}));

vi.mock("@/views/mods/tabs/modOrder/modals/useModOrderModals", () => ({
  default: () => undefined,
}));
vi.mock("@/views/mods/tabs/modOrder/ToolRow", () => ({ default: () => null }));
vi.mock("@/views/mods/tabs/modOrder/ModDetails", () => ({
  default: () => null,
}));
vi.mock("@/hooks/nexusmods/useModinfos", () => ({
  default: () => ({ modinfos: new Map(), modfiles: new Map() }),
}));
vi.mock("@/hooks/useDragAndDrop", () => ({ useDragAndDrop: vi.fn() }));
beforeEach(() => {
  vi.clearAllMocks();
  useTestMods.setState({ mods: library });
  vi.mocked(updateModsStore).mockImplementation((update) => {
    if (update.type === "updated-all")
      useTestMods.setState({ mods: update.message.mods });
  });
  vi.mocked(commands.editModProfiles).mockResolvedValue(catalog);
});

it("updates the active label and both live stores only after deployment succeeds", async () => {
  const managed = {
    enabled: true,
    mods: library.map((mod) => ({ ...mod, enabled: mod.key === "Bravo" })),
    state: [],
  };
  vi.mocked(commands.activateModProfile)
    .mockRejectedValueOnce(new Error("Missing mod"))
    .mockResolvedValueOnce([{ ...catalog, active: "b" }, managed, ["v.ba2"]]);
  render(<ModOrderTab />);
  await screen.findByText("Alpha");
  fireEvent.click(
    screen.getByRole("button", { name: /modProfiles.title Gameplay/ }),
  );
  fireEvent.click(screen.getByRole("menuitemradio", { name: /Graphics/ }));
  expect(
    screen.getByRole("button", { name: /modProfiles.title Graphics/ }),
  ).toHaveAttribute("aria-expanded", "false");
  expect(commands.activateModProfile).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("modProfiles.activate"));
  await screen.findByText("Missing mod");
  expect(screen.getByRole("status")).toHaveTextContent("Gameplay");
  expect(screen.queryByText("Bravo")).toBeNull();
  expect(updateModsStore).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("modProfiles.activate"));
  await screen.findByText("Bravo");
  expect(screen.queryByText("Alpha")).toBeNull();
  expect(updateModsStore).toHaveBeenCalledWith({
    type: "updated-all",
    message: managed,
  });
  expect(useResourceListStore.getState().setResources).toHaveBeenCalledWith([
    "v.ba2",
  ]);
});

it("lets the keyboard explore profiles and dismiss the menu without switching", async () => {
  render(<ModOrderTab />);
  const picker = await screen.findByRole("button", {
    name: /modProfiles.title Gameplay/,
  });
  picker.focus();
  fireEvent.keyDown(picker, { key: "ArrowDown" });
  const current = await screen.findByRole("menuitemradio", {
    name: /Gameplay/,
    checked: true,
  });
  await waitFor(() => expect(current).toHaveFocus());
  fireEvent.keyDown(current, { key: "ArrowDown" });
  const next = screen.getByRole("menuitemradio", {
    name: /Graphics/,
    checked: false,
  });
  expect(next).toHaveFocus();
  fireEvent.keyDown(next, { key: "Escape" });
  await waitFor(() => expect(picker).toHaveAttribute("aria-expanded", "false"));
  expect(picker).toHaveFocus();
  expect(commands.activateModProfile).not.toHaveBeenCalled();
});

it("cancelling deletion keeps the selected profile", async () => {
  vi.mocked(confirmModal).mockResolvedValue(false);
  render(<ModOrderTab />);
  await screen.findByText("Alpha");
  fireEvent.click(screen.getByText("modProfiles.manage"));
  fireEvent.click(await screen.findByText("modProfiles.delete"));
  await waitFor(() => expect(confirmModal).toHaveBeenCalledTimes(1));
  expect(commands.editModProfiles).toHaveBeenCalledTimes(1);
  expect(
    screen.getByRole("button", { name: /modProfiles.title Gameplay/ }),
  ).toBeEnabled();
});

it("defaults to saved members, scopes bulk changes and can browse the full library", async () => {
  render(<ModOrderTab />);
  await screen.findByText("Alpha");
  expect(screen.getByText("Charlie")).toBeVisible();
  expect(screen.queryByText("Bravo")).toBeNull();
  fireEvent.click(
    screen.getByRole("checkbox", { name: "modProfiles.toggleVisible" }),
  );
  const update = setMods.mock.calls[0][0];
  const allEnabled = library.map((m) => ({ ...m, enabled: true }));
  expect(update(allEnabled).map((m: ManagedMod) => m.enabled)).toEqual([
    false,
    true,
    false,
  ]);
  fireEvent.click(screen.getByRole("button", { name: /modProfiles.allMods/ }));
  expect(screen.getByText("Bravo")).toBeVisible();
  fireEvent.click(
    screen.getByRole("button", { name: /modProfiles.profileMods/ }),
  );
  expect(screen.queryByText("Bravo")).toBeNull();
});

it("keeps hidden mods in their load-order positions when visible rows move", () => {
  const [a, b, c] = library;
  expect(mergeModOrder(library, [a, c], [c, a])).toEqual([c, b, a]);
  expect(mergeModOrder(library, [a, c], [a, a])).toBe(library);
});

it("hides an unchecked profile member immediately and restores it when re-enabled in All mods", async () => {
  render(<ModOrderTab />);
  await screen.findByRole("button", { name: /modProfiles.profileMods/ });
  const rowCheckbox = () =>
    within(screen.getByRole("row", { name: /Alpha/ })).getByRole("checkbox");
  fireEvent.click(rowCheckbox());
  expect(screen.queryByText("Alpha")).toBeNull();
  expect(screen.getByText("Charlie")).toBeVisible();
  expect(screen.queryByText("Bravo")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: /modProfiles.allMods/ }));
  expect(rowCheckbox()).not.toBeChecked();
  fireEvent.click(rowCheckbox());
  fireEvent.click(
    screen.getByRole("button", { name: /modProfiles.profileMods/ }),
  );
  expect(rowCheckbox()).toBeChecked();
});

it("updates the chosen library row from a local file and leaves it alone on cancellation", async () => {
  const file = "Downloads/Bravo 2.0.zip";
  vi.mocked(open).mockResolvedValue(file);
  vi.mocked(openModal)
    .mockResolvedValueOnce(undefined)
    .mockResolvedValueOnce("2.0");
  const managed = { enabled: true, mods: library, state: [] };
  vi.mocked(commands.updateModFromFile).mockResolvedValue([
    catalog,
    managed,
    ["Bravo.ba2"],
  ]);
  render(<ModOrderTab />);
  await screen.findByText("Alpha");
  fireEvent.click(screen.getByRole("button", { name: /modProfiles.allMods/ }));
  const button = screen.getAllByRole("button", {
    name: "mods.modOrderTab.table.rows.updateButton",
  })[1];
  fireEvent.click(button);
  await waitFor(() => expect(openModal).toHaveBeenCalledTimes(1));
  expect(commands.updateModFromFile).not.toHaveBeenCalled();
  fireEvent.click(button);
  await waitFor(() =>
    expect(commands.updateModFromFile).toHaveBeenCalledWith(
      game,
      "Bravo",
      file,
      "2.0",
      {},
      true,
    ),
  );
  expect(updateModsStore).toHaveBeenCalledWith({
    type: "updated-all",
    message: managed,
  });
});
