import { commands, ModProfileCatalog, Profile } from "@/commands/bindings";
import { confirmModal } from "@/hooks/useModal";
import { updateModsStore } from "@/stores/mods";
import { useResourceListStore } from "@/stores/resourceList";
import ModProfiles from "@/views/mods/tabs/modOrder/ModProfiles";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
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
const catalog: ModProfileCatalog = {
  version: 1,
  active: "a",
  profiles: [
    { id: "a", name: "Gameplay", enabled: true, selected: {} },
    { id: "b", name: "Graphics", enabled: true, selected: {} },
  ],
};
vi.mock("@/commands/bindings", () => ({
  commands: { editModProfiles: vi.fn(), activateModProfile: vi.fn() },
}));
vi.mock("@/stores/profiles", () => ({ useProfilesStore: () => game }));
vi.mock("@/stores/mods", () => ({
  useModsStore: (
    selector: (data: { mods: never[]; enabled: boolean }) => unknown,
  ) => selector({ mods: [], enabled: true }),
  updateModsStore: vi.fn(),
  modsStoreSync: { flushSave: vi.fn(), getSaveState: () => ({ error: null }) },
}));
vi.mock("@/stores/settings", () => ({
  useSettingsStore: {
    getState: () => ({ modManager: {}, bypassIniReadonly: true }),
  },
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
  loadingModal: () => ({ open: vi.fn(), close: vi.fn() }),
}));
vi.mock("react-i18next", () => ({
  useTranslation: () => ({
    t: (key: string, opts?: { name: string }) =>
      opts ? key + " " + opts.name : key,
  }),
}));

beforeEach(() => {
  vi.clearAllMocks();
  vi.mocked(commands.editModProfiles).mockResolvedValue(catalog);
});

it("updates the active label and both live stores only after deployment succeeds", async () => {
  const managed = { enabled: true, mods: [], state: [] };
  vi.mocked(commands.activateModProfile)
    .mockRejectedValueOnce(new Error("Missing mod"))
    .mockResolvedValueOnce([{ ...catalog, active: "b" }, managed, ["v.ba2"]]);
  render(<ModProfiles />);
  await screen.findByText("modProfiles.active Gameplay");
  fireEvent.change(screen.getByRole("combobox"), { target: { value: "b" } });
  fireEvent.click(screen.getByText("modProfiles.activate"));
  await screen.findByText("Missing mod");
  expect(screen.getByRole("status")).toHaveTextContent("Gameplay");
  expect(updateModsStore).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("modProfiles.activate"));
  await screen.findByText("modProfiles.active Graphics");
  expect(updateModsStore).toHaveBeenCalledWith({
    type: "updated-all",
    message: managed,
  });
  expect(useResourceListStore.getState().setResources).toHaveBeenCalledWith([
    "v.ba2",
  ]);
});

it("cancelling deletion keeps the selected profile", async () => {
  vi.mocked(confirmModal).mockResolvedValue(false);
  render(<ModProfiles />);
  await screen.findByText("modProfiles.active Gameplay");
  fireEvent.click(screen.getByText("modProfiles.manage"));
  fireEvent.click(await screen.findByText("modProfiles.delete"));
  await waitFor(() => expect(confirmModal).toHaveBeenCalledTimes(1));
  expect(commands.editModProfiles).toHaveBeenCalledTimes(1);
  expect(screen.getByRole("combobox")).toHaveValue("a");
});
