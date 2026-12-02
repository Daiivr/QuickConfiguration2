import { commands, ModInstallationState, Profile } from "@/commands/bindings";
import { commandErrorToString, isAnyError } from "@/commands/errors";
import { useAsync } from "@/hooks/async";
import { confirmModal } from "@/hooks/useModal";
import { useProfilesStore } from "@/stores/profiles";
import { faPenToSquare } from "@fortawesome/free-solid-svg-icons";
import { FontAwesomeIcon } from "@fortawesome/react-fontawesome";
import { useState } from "react";
import { Alert, Button, Form, Modal } from "react-bootstrap";
import { useTranslation } from "react-i18next";

const describe = (e: unknown) =>
  isAnyError(e) ? commandErrorToString(e) : String(e);
const editorText = (s: string) =>
  s.replace(/^\uFEFF/, "").replace(/\r\n/g, "\n");

function Editor({
  profile,
  modKey,
  files,
  onClose,
}: {
  profile: Profile;
  modKey: string;
  files: string[];
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const label = (key: string) => t("mods.modOrderTab.detailsPane." + key);
  const [file, setFile] = useState(files[0]);
  const [original, setOriginal] = useState("");
  const [draft, setDraft] = useState("");
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState(false);
  const [error, setError] = useState("");
  const dirty = draft !== editorText(original);
  const read = useAsync<string>({
    promiseFn: () => commands.modsEditSettings(profile, modKey, file, null),
    watch: [profile, modKey, file],
    onResolved: (value) => {
      setOriginal(value);
      setDraft(editorText(value));
      setError("");
      setSaved(false);
    },
  });
  const pending = read.isPending || saving;
  const discard = async () =>
    !dirty ||
    (await confirmModal({
      title: label("editSettings"),
      children: label("discardSettings"),
    }));
  async function close() {
    if (!pending && (await discard())) onClose();
  }
  async function save() {
    setSaving(true);
    setError("");
    try {
      const newline =
        original.includes("\r\n") &&
        !original.replaceAll("\r\n", "").includes("\n")
          ? "\r\n"
          : "\n";
      const contents =
        (original.startsWith("\uFEFF") ? "\uFEFF" : "") +
        draft.replaceAll("\n", newline);
      const value = await commands.modsEditSettings(profile, modKey, file, {
        original,
        contents,
      });
      setOriginal(value);
      setDraft(editorText(value));
      setSaved(true);
    } catch (e) {
      setError(describe(e));
    } finally {
      setSaving(false);
    }
  }
  return (
    <Modal
      show
      onHide={() => void close()}
      size="lg"
      centered
      aria-labelledby="live-settings-title"
    >
      <Modal.Header closeButton={!pending}>
        <Modal.Title id="live-settings-title">
          {label("editSettings")}
        </Modal.Title>
      </Modal.Header>
      <Modal.Body>
        {files.length > 1 && (
          <Form.Select
            className="mb-2"
            aria-label={label("settingsFile")}
            value={file}
            disabled={pending}
            onChange={async (e) => {
              const name = e.target.value;
              if (await discard()) {
                setError("");
                setSaved(false);
                setFile(name);
              }
            }}
          >
            {files.map((name) => (
              <option key={name}>{name}</option>
            ))}
          </Form.Select>
        )}
        <Form.Label htmlFor="live-settings-content" className="text-break">
          {profile.installationPath}
          {/[\\/]/.test(profile.installationPath.slice(-1))
            ? ""
            : profile.installationPath.includes("\\")
              ? "\\"
              : "/"}
          {file}
        </Form.Label>
        <Form.Control
          as="textarea"
          id="live-settings-content"
          rows={15}
          spellCheck={false}
          className="font-monospace"
          disabled={pending || !!read.error}
          value={read.isPending || read.error ? "" : draft}
          onChange={(e) => {
            setDraft(e.target.value);
            setSaved(false);
          }}
        />
        {(error || read.error) && (
          <Alert variant="danger" className="mt-2 mb-0">
            {error || describe(read.error)}
          </Alert>
        )}
        {saved && <small role="status">{label("settingsSaved")}</small>}
      </Modal.Body>
      <Modal.Footer>
        <Button
          variant="outline-secondary"
          disabled={pending}
          onClick={async () => {
            if (await discard()) read.reload();
          }}
        >
          {label("reloadFile")}
        </Button>
        <Button
          variant="secondary"
          disabled={pending}
          onClick={() => void close()}
        >
          {label("closeEditor")}
        </Button>
        <Button
          disabled={pending || !!read.error || !dirty}
          onClick={() => void save()}
        >
          {t("common.saveButton")}
        </Button>
      </Modal.Footer>
    </Modal>
  );
}

export default function ModSettingsEditor({
  modKey,
  state,
}: {
  modKey: string;
  state?: ModInstallationState;
}) {
  const { t } = useTranslation();
  const profile = useProfilesStore((s) => s.getSelectedProfile());
  const [open, setOpen] = useState(false);
  const lookup = useAsync({
    promiseFn: () =>
      profile
        ? commands.modsListSettings(profile, modKey)
        : Promise.resolve({ deployed: false, files: [] }),
    watch: [profile, modKey, state],
  });
  if (lookup.error)
    return (
      <Alert variant="warning">
        {describe(lookup.error)}{" "}
        <Button size="sm" variant="outline-secondary" onClick={lookup.reload}>
          {t("mods.modOrderTab.detailsPane.reloadFile")}
        </Button>
      </Alert>
    );
  if (lookup.isPending || !lookup.data?.files.length || !profile) return null;
  return (
    <div>
      <Button
        size="sm"
        variant="outline-primary"
        disabled={!lookup.data.deployed}
        onClick={() => setOpen(true)}
      >
        <FontAwesomeIcon icon={faPenToSquare} className="me-2" />
        {t("mods.modOrderTab.detailsPane.editSettings")}
      </Button>
      {!lookup.data.deployed && (
        <Form.Text className="d-block">
          {t("mods.modOrderTab.detailsPane.deploySettings")}
        </Form.Text>
      )}
      {open && lookup.data.deployed && (
        <Editor
          profile={profile}
          modKey={modKey}
          files={lookup.data.files}
          onClose={() => setOpen(false)}
        />
      )}
    </div>
  );
}
