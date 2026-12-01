import {
  commands,
  ModProfileCatalog,
  ModProfileEdit,
} from "@/commands/bindings";
import { commandErrorToString, isAnyError } from "@/commands/errors";
import { confirmModal, loadingModal } from "@/hooks/useModal";
import { modsStoreSync, updateModsStore, useModsStore } from "@/stores/mods";
import { useProfilesStore } from "@/stores/profiles";
import {
  resourceListStoreSync,
  useResourceListStore,
} from "@/stores/resourceList";
import { useSettingsStore } from "@/stores/settings";
import { css } from "@emotion/react";
import { FontAwesomeIcon } from "@fortawesome/react-fontawesome";
import {
  faLayerGroup,
  faSliders,
  faCheck,
} from "@fortawesome/free-solid-svg-icons";
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Dropdown, Form, Modal } from "react-bootstrap";
import { useTranslation } from "react-i18next";

const profileBar = css`
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 12px;
  padding: 9px 12px;
  background: linear-gradient(100deg, rgba(var(--bs-primary-rgb), .09), transparent 55%), var(--bs-tertiary-bg);
  border: 1px solid var(--bs-border-color);
  border-inline-start: 3px solid var(--bs-primary);
  border-radius: 8px;

  .profile-icon {
    width: 36px;
    height: 36px;
    display: grid;
    place-items: center;
    border-radius: 8px;
    background: rgba(var(--bs-primary-rgb), .18);
    color: var(--bs-emphasis-color);
  }
  .profile-picker { min-width: 0; max-width: min(100%, 20rem); }
  .profile-picker label {
    display: block;
    margin: 0;
    font-size: .71rem;
    font-weight: 600;
    letter-spacing: .045em;
    color: var(--bs-secondary-color);
  }
  .profile-picker select {
    width: auto;
    max-width: 100%;
    padding: 0 1.5rem 0 0;
    background-color: transparent;
    background-position: right .15rem center;
    border: 0;
    border-radius: 3px;
    color: var(--bs-emphasis-color);
    font-weight: 650;
    font-size: 1.12rem;
    text-overflow: ellipsis;
    cursor: pointer;
  }
  .profile-picker option { background: var(--bs-body-bg); }
  .profile-status {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 8px;
    border: 1px solid var(--bs-border-color);
    border-radius: 100px;
    font-size: .75rem;
    overflow-wrap: anywhere;
    color: var(--bs-secondary-color);
  }
  .profile-status svg { color: var(--bs-success-text-emphasis); }
  .profile-actions .btn-outline-secondary {
    --bs-btn-color: var(--bs-body-color);
    --bs-btn-border-color: var(--bs-secondary-color);
  }
  .profile-actions { display: flex; align-items: center; gap: 6px; margin-inline-start: auto; }
`;

type NameAction = "create" | "rename" | "duplicate";
const describe = (reason: unknown) =>
  isAnyError(reason) ? commandErrorToString(reason) : String(reason);

export default function ModProfiles({
  catalog,
  setCatalog,
  onActivate,
}: {
  catalog: ModProfileCatalog | null | undefined;
  setCatalog: (catalog: ModProfileCatalog | null | undefined) => void;
  onActivate: () => void;
}) {
  const { t } = useTranslation();
  const game = useProfilesStore((s) => s.getSelectedProfile());
  const mods = useModsStore((s) => s.mods);
  const enabled = useModsStore((s) => s.enabled);
  const [selected, select] = useState("");
  const [action, setAction] = useState<NameAction>();
  const [name, setName] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const locked = useRef(false);
  const chosen = catalog?.profiles.find((p) => p.id === selected);
  const active = catalog?.profiles.find((p) => p.id === catalog.active);
  const changed =
    active &&
    (active.enabled !== enabled ||
      mods.some((m) => m.enabled !== Object.hasOwn(active.selected, m.key)) ||
      Object.keys(active.selected).some((k) => !mods.some((m) => m.key === k)));

  useEffect(() => {
    let current = true;
    setCatalog(undefined);
    select("");
    setError("");
    if (game)
      void commands
        .editModProfiles(game, { type: "list" })
        .then((data) => {
          if (!current) return;
          setCatalog(data);
          select(data.active ?? data.profiles[0]?.id ?? "");
        })
        .catch((reason: unknown) => {
          if (current) {
            setError(describe(reason));
            setCatalog(null);
          }
        });
    return () => {
      current = false;
    };
  }, [game, setCatalog]);

  async function run(
    change: ModProfileEdit | { type: "activate"; id: string },
  ) {
    if (!game || locked.current) return;
    locked.current = true;
    setBusy(true);
    setError("");
    const progress = loadingModal();
    try {
      if (
        change.type === "delete" ||
        change.type === "capture" ||
        change.type === "restorePrevious"
      ) {
        if (
          !(await confirmModal({
            title: t("modProfiles." + change.type),
            children: t(
              "modProfiles.confirm" +
                (change.type === "delete"
                  ? "Delete"
                  : change.type === "restorePrevious"
                    ? "Restore"
                    : "Capture"),
              { name: chosen?.name },
            ),
          }))
        )
          return;
      }
      progress.open({
        label: t(
          change.type === "activate"
            ? "modProfiles.switching"
            : "common.loading",
        ),
      });
      await modsStoreSync.flushSave();
      const modError = modsStoreSync.getSaveState().error;
      if (modError) throw modError;
      let data: ModProfileCatalog;
      if (change.type === "activate") {
        await resourceListStoreSync.flushSave();
        const resourceError = resourceListStoreSync.getSaveState().error;
        if (resourceError) throw resourceError;
        const [result, managed, resources] = await commands.activateModProfile(
          game,
          change.id,
          useSettingsStore.getState().modManager,
          useSettingsStore.getState().bypassIniReadonly,
        );
        updateModsStore({ type: "updated-all", message: managed });
        useResourceListStore.getState().setResources(resources);
        resourceListStoreSync.cancelSave();
        data = result;
        onActivate();
      } else {
        data = await commands.editModProfiles(game, change);
      }
      setCatalog(data);
      select(
        change.type === "create" || change.type === "duplicate"
          ? (data.profiles.at(-1)?.id ?? "")
          : data.profiles.some((p) => p.id === selected)
            ? selected
            : (data.active ?? data.profiles[0]?.id ?? ""),
      );
      setAction(undefined);
    } catch (reason) {
      setError(describe(reason));
    } finally {
      await progress.close();
      locked.current = false;
      setBusy(false);
    }
  }

  function askName(kind: NameAction) {
    setError("");
    setName(kind === "rename" ? (chosen?.name ?? "") : "");
    setAction(kind);
  }

  return (
    <div className="px-2 py-2">
      <section aria-label={t("modProfiles.title")} css={profileBar}>
        <span className="profile-icon" aria-hidden="true">
          <FontAwesomeIcon icon={faLayerGroup} />
        </span>
        <div className="profile-picker">
          <Form.Label htmlFor="mod-profile-selector">
            {t("modProfiles.title")}
          </Form.Label>
          <Form.Select
            id="mod-profile-selector"
            value={selected}
            disabled={busy || !catalog?.profiles.length}
            onChange={(e) => select(e.target.value)}
          >
            {!catalog?.profiles.length && (
              <option value="">
                {t(
                  catalog === undefined
                    ? "common.loading"
                    : "modProfiles.empty",
                )}
              </option>
            )}
            {catalog?.profiles.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </Form.Select>
        </div>
        <span className="profile-status" role="status">
          <FontAwesomeIcon icon={active && !changed ? faCheck : faLayerGroup} />
          {active
            ? chosen?.id === active.id
              ? t(
                  changed
                    ? "modProfiles.editedLabel"
                    : "modProfiles.activeLabel",
                )
              : t(changed ? "modProfiles.modified" : "modProfiles.active", {
                  name: active.name,
                })
            : t("modProfiles.noActive")}
        </span>
        <div className="profile-actions">
          {chosen && (
            <Button
              variant={
                chosen.id === active?.id && !changed
                  ? "outline-secondary"
                  : "primary"
              }
              size="sm"
              disabled={busy}
              onClick={() => void run({ type: "activate", id: selected })}
            >
              {t(
                chosen.id === active?.id
                  ? "modProfiles.reapply"
                  : "modProfiles.activate",
              )}
            </Button>
          )}
          <Dropdown>
            <Dropdown.Toggle
              variant="outline-secondary"
              size="sm"
              disabled={busy || !catalog}
            >
              <FontAwesomeIcon icon={faSliders} className="me-1" />{" "}
              {t("modProfiles.manage")}
            </Dropdown.Toggle>
            <Dropdown.Menu>
              {(["create", "rename", "duplicate"] as const).map((kind) => (
                <Dropdown.Item
                  key={kind}
                  disabled={kind !== "create" && !chosen}
                  onClick={() => askName(kind)}
                >
                  {t("modProfiles." + kind)}
                </Dropdown.Item>
              ))}
              <Dropdown.Item
                disabled={!chosen}
                onClick={() => void run({ type: "capture", id: selected })}
              >
                {t("modProfiles.capture")}
              </Dropdown.Item>
              <Dropdown.Divider />
              <Dropdown.Item
                disabled={!chosen}
                onClick={() => void run({ type: "delete", id: selected })}
              >
                {t("modProfiles.delete")}
              </Dropdown.Item>
            </Dropdown.Menu>
          </Dropdown>
        </div>
      </section>
      {error && !action && (
        <Alert variant="danger" className="my-2">
          {error}{" "}
          {!catalog && (
            <Button
              variant="outline-secondary"
              size="sm"
              disabled={busy}
              onClick={() => void run({ type: "restorePrevious" })}
            >
              {t("modProfiles.restorePrevious")}
            </Button>
          )}
        </Alert>
      )}
      <Modal show={!!action} onHide={() => setAction(undefined)} centered>
        <Form
          onSubmit={(e) => {
            e.preventDefault();
            if (action === "create") void run({ type: action, name });
            else if (action) void run({ type: action, id: selected, name });
          }}
        >
          <Modal.Header closeButton>
            <Modal.Title>{action && t("modProfiles." + action)}</Modal.Title>
          </Modal.Header>
          <Modal.Body>
            <Form.Group controlId="mod-profile-name">
              <Form.Label>{t("modProfiles.name")}</Form.Label>
              <Form.Control
                autoFocus
                required
                value={name}
                onChange={(e) => setName(e.target.value)}
              />
            </Form.Group>
            {action === "create" && (
              <Form.Text>{t("modProfiles.captureHint")}</Form.Text>
            )}
            {error && (
              <Alert variant="danger" className="mt-2">
                {error}
              </Alert>
            )}
          </Modal.Body>
          <Modal.Footer>
            <Button variant="secondary" onClick={() => setAction(undefined)}>
              {t("common.cancel")}
            </Button>
            <Button type="submit" disabled={busy || !name.trim()}>
              {action && t("modProfiles." + action)}
            </Button>
          </Modal.Footer>
        </Form>
      </Modal>
    </div>
  );
}
