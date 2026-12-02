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
  faChevronDown,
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
  .profile-picker .dropdown-toggle {
    display: inline-flex; align-items: center; justify-content: space-between;
    gap: 1rem; min-width: 7rem; max-width: 100%; padding: .12rem .45rem;
    margin-inline-start: -.45rem; border: 1px solid transparent;
    color: var(--bs-emphasis-color); font-size: 1.1rem; font-weight: 650;
  }
  .profile-picker .dropdown-toggle span {
    overflow: hidden; white-space: nowrap; text-overflow: ellipsis;
  }
  .profile-picker .dropdown-toggle::after { display: none; }
  .profile-picker .dropdown-toggle svg { font-size: .65rem; color: var(--bs-secondary-color); }
  .profile-picker .dropdown-toggle[aria-expanded="true"] svg { transform: rotate(180deg); }
  .profile-picker .dropdown-toggle:is(:hover, [aria-expanded="true"]) {
    border-color: var(--bs-border-color); background: var(--bs-body-bg);
  }
  .profile-picker .dropdown-toggle:focus-visible,
  .profile-picker .dropdown-item:focus-visible {
    outline: 2px solid var(--bs-primary); outline-offset: -2px; box-shadow: none;
  }
  .profile-picker .dropdown-menu {
    width: min(17rem, calc(100vw - 2rem)); min-width: 0;
    max-height: min(22rem, 60vh); overflow-y: auto; padding: .35rem;
    background: var(--bs-body-bg); border: 1px solid var(--bs-border-color);
    border-radius: .65rem; box-shadow: 0 .5rem 1.4rem rgba(0, 0, 0, .28);
  }
  .profile-picker .dropdown-item {
    display: grid; grid-template-columns: minmax(0, 1fr) 1rem;
    align-items: center; gap: .75rem; padding: .55rem .7rem;
    white-space: normal; overflow-wrap: anywhere; border-radius: .4rem;
    color: var(--bs-body-color);
  }
  .profile-picker .dropdown-item + .dropdown-item { margin-top: .15rem; }
  .profile-picker .dropdown-item[aria-checked="true"] { background: rgba(var(--bs-primary-rgb), .14); }
  .profile-picker .dropdown-item:hover { background: var(--bs-tertiary-bg); }
  .profile-picker .dropdown-item strong { display: block; line-height: 1.3; }
  .profile-picker .dropdown-item small { color: var(--bs-secondary-color); }
  .profile-picker .dropdown-item svg { color: var(--bs-primary-text-emphasis); }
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
          <Form.Label id="mod-profile-label" htmlFor="mod-profile-selector">
            {t("modProfiles.title")}
          </Form.Label>
          <Dropdown
            onSelect={(id) => {
              if (id !== null) select(id);
            }}
            focusFirstItemOnShow="keyboard"
          >
            <Dropdown.Toggle
              id="mod-profile-selector"
              variant="link"
              className="text-decoration-none"
              aria-haspopup="menu"
              aria-labelledby="mod-profile-label mod-profile-value"
              disabled={busy || !catalog?.profiles.length}
            >
              <span id="mod-profile-value">
                {chosen?.name ??
                  t(
                    catalog === undefined
                      ? "common.loading"
                      : "modProfiles.empty",
                  )}
              </span>
              <FontAwesomeIcon icon={faChevronDown} />
            </Dropdown.Toggle>
            <Dropdown.Menu role="menu" aria-labelledby="mod-profile-label">
              {catalog?.profiles.map((profile) => (
                <Dropdown.Item
                  key={profile.id}
                  as="button"
                  type="button"
                  role="menuitemradio"
                  aria-checked={profile.id === selected}
                  eventKey={profile.id}
                >
                  <span>
                    <strong>{profile.name}</strong>
                    <small>
                      {t("modProfiles.members", {
                        count: Object.keys(profile.selected).length,
                      })}
                      {profile.id === catalog.active && (
                        <> · {t("modProfiles.activeLabel")}</>
                      )}
                    </small>
                  </span>
                  {profile.id === selected && (
                    <FontAwesomeIcon icon={faCheck} />
                  )}
                </Dropdown.Item>
              ))}
            </Dropdown.Menu>
          </Dropdown>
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
