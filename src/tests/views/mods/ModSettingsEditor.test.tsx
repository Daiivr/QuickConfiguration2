import { commands, Profile } from "@/commands/bindings";
import { confirmModal } from "@/hooks/useModal";
import ModSettingsEditor from "@/views/mods/tabs/modOrder/ModSettingsEditor";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { vi } from "vitest";

const profile = { installationPath: "Game", modsPath: "Mods" } as Profile;
vi.mock("@/stores/profiles", () => ({ useProfilesStore: () => profile }));
vi.mock("@/commands/bindings", () => ({
  commands: { modsListSettings: vi.fn(), modsEditSettings: vi.fn() },
}));
vi.mock("@/hooks/useModal", () => ({ confirmModal: vi.fn() }));
vi.mock("react-i18next", () => ({
  useTranslation: () => ({ t: (key: string) => key.split(".").at(-1) }),
}));
beforeEach(() => vi.resetAllMocks());

it("opens a deployed config, saves with its original BOM and line endings, and retains the draft on conflict", async () => {
  const file = "Data/HUDChallenges.json";
  const original = '\uFEFF{\r\n  "x": 10\r\n}';
  const contents = original.replace("10", "12");
  vi.mocked(commands.modsListSettings).mockResolvedValue({
    deployed: true,
    files: [file],
  });
  vi.mocked(commands.modsEditSettings)
    .mockResolvedValueOnce(original)
    .mockRejectedValueOnce(new Error("File changed"))
    .mockResolvedValueOnce(contents);
  render(<ModSettingsEditor modKey="hud" />);
  fireEvent.click(await screen.findByRole("button", { name: "editSettings" }));
  const area = await screen.findByRole("textbox");
  await waitFor(() => expect(area).toHaveValue('{\n  "x": 10\n}'));
  fireEvent.change(area, { target: { value: '{\n  "x": 12\n}' } });
  fireEvent.click(screen.getByRole("button", { name: "saveButton" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("File changed");
  expect(area).toHaveValue('{\n  "x": 12\n}');
  vi.mocked(confirmModal).mockResolvedValue(false);
  fireEvent.click(screen.getByRole("button", { name: "closeEditor" }));
  await waitFor(() => expect(confirmModal).toHaveBeenCalled());
  expect(screen.getByRole("dialog")).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "saveButton" }));
  await screen.findByText("settingsSaved");
  expect(commands.modsEditSettings).toHaveBeenLastCalledWith(
    profile,
    "hud",
    file,
    { original, contents },
  );
});

it("shows detected files before deployment without offering to save into staging", async () => {
  vi.mocked(commands.modsListSettings).mockResolvedValue({
    deployed: false,
    files: ["HUDChallenges.json"],
  });
  render(<ModSettingsEditor modKey="hud" />);
  expect(
    await screen.findByRole("button", { name: "editSettings" }),
  ).toBeDisabled();
  expect(commands.modsEditSettings).not.toHaveBeenCalled();
});
