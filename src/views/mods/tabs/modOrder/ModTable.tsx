import {
  ManagedMod,
  ModInstallationState,
  NexusModsModFileInfo,
  NexusModsModInfo,
} from "@/commands/bindings";
import { mergeModOrder } from "./mergeModOrder";
import { Entry, FlexCol, FlexRow } from "@/components/common";
import useModinfos from "@/hooks/nexusmods/useModinfos";
import { useDragAndDrop } from "@/hooks/useDragAndDrop";
import { modsEventBus } from "@/services/mods";
import { useModsStore } from "@/stores/mods";
import { useSettingsStore } from "@/stores/settings";
import {
  determineLatestModVersion,
  isModInstallOutdated,
} from "@/utils/nexusmods";
import { css } from "@emotion/react";
import {
  faCloudArrowDown,
  faArrowsRotate,
  faGripVertical,
  faQuestionCircle,
  faSearch,
  faThumbsDown,
  faThumbsUp,
  faTrash,
  faX,
} from "@fortawesome/free-solid-svg-icons";
import { FontAwesomeIcon } from "@fortawesome/react-fontawesome";
import classNames from "classnames";
import {
  type SetStateAction,
  memo,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  Button,
  Form,
  InputGroup,
  OverlayTrigger,
  Table,
  Tooltip,
} from "react-bootstrap";
import { useTranslation } from "react-i18next";

const scopeButton = css`
  border: 1px solid transparent;
  background: transparent;
  color: var(--bs-secondary-color);
  padding: 3px 9px;
  border-radius: 5px;
  font-size: .82rem;
  font-weight: 600;
  &[aria-pressed="true"] {
    color: var(--bs-emphasis-color);
    background: var(--bs-tertiary-bg);
    border-color: var(--bs-border-color);
    box-shadow: inset 0 -2px var(--bs-primary);
  }
  &:hover { color: var(--bs-emphasis-color); }
  span { margin-inline-start: 3px; font-variant-numeric: tabular-nums; opacity: .75; }
`;

const ModTableRow = memo(function ModTableRow(props: {
  mod: ManagedMod;
  state?: ModInstallationState;
  modinfo?: NexusModsModInfo;
  modfile?: NexusModsModFileInfo;
  selected: boolean;
  focused: boolean;
  showNexusModsTitle: boolean;
  onEnable: (modKey: string) => void;
  onDisable: (modKey: string) => void;
  onSelect: (modKey: string) => void;
  onDelete: (modKey: string) => void;
  onUpdate: (modKey: string) => void;
  onUpdateFromFile: (mod: ManagedMod) => void;
  onFocusRow: (modKey: string) => void;
}) {
  const { t } = useTranslation();

  // TODO: Cleanup
  const modName =
    props.showNexusModsTitle && props.modinfo?.name
      ? props.modinfo.name
      : props.mod.title;
  const latestVersion = determineLatestModVersion({
    modinfo: props.modinfo,
    modfile: props.modfile,
  });
  const isOutdated = isModInstallOutdated({
    mod: props.mod,
    modinfo: props.modinfo,
    modfile: props.modfile,
  });
  let needsDeployment = false;
  let status = t("mods.modOrderTab.table.rows.status.enabled");
  if (props.mod.enabled && props.state) {
    if (props.mod.options.rootFolder !== props.state.rootFolder) {
      needsDeployment = true;
      status = t("mods.modOrderTab.table.rows.status.redeployPending");
    }
  }
  if (props.mod.enabled && !props.state) {
    status = t("mods.modOrderTab.table.rows.status.deployPending");
    needsDeployment = true;
  }
  if (!props.mod.enabled && props.state) {
    status = t("mods.modOrderTab.table.rows.status.removePending");
    needsDeployment = true;
  }
  if (!props.mod.enabled && !props.state)
    status = t("mods.modOrderTab.table.rows.status.disabled");
  const rootFolder = props.mod.options.rootFolder || ".";
  let endorsement, endorsementIcon;
  switch (props.modinfo?.endorseStatus) {
    case "Endorsed":
      endorsement = t("mods.modOrderTab.table.rows.endorsed");
      endorsementIcon = faThumbsUp;
      break;
    case "Abstained":
      endorsement = t("mods.modOrderTab.table.rows.abstained");
      endorsementIcon = faThumbsDown;
      break;
    case "Undecided":
      endorsement = t("mods.modOrderTab.table.rows.undecided");
      endorsementIcon = faQuestionCircle;
      break;
    default:
      endorsement = "-/-";
      endorsementIcon = undefined;
      break;
  }
  const description = [
    t("common.mod", { count: 1 }),
    modName
      ? modName + t("common.aVersion", { version: props.mod.version })
      : undefined,
    status,
    t("mods.modOrderTab.table.header.rootFolder") + " " + rootFolder,
    props.modinfo?.endorseStatus
      ? t("mods.modOrderTab.table.header.endorsement") + ": " + endorsement
      : undefined,
  ]
    .filter((x) => !!x)
    .join(", ");

  return (
    <tr
      key={props.mod.key}
      className={classNames(
        {
          selected: props.selected,
        },
        "allow-drag",
      )}
      data-mod-key={props.mod.key}
      tabIndex={props.focused ? 0 : -1}
      aria-selected={props.selected}
      aria-label={description}
      draggable={true}
      onFocus={() => props.onFocusRow(props.mod.key)}
    >
      <td className="center" css={css`padding: 0 !important;`}>
        <FontAwesomeIcon
          icon={faGripVertical}
          className="drag-handle"
          css={css`
            padding: 5px 10px 2px;

            &:hover {
              cursor: grab;
            }
          `}
        />
      </td>
      <td className="center">
        <Form.Check
          checked={props.mod.enabled}
          onChange={(ev) => {
            if (ev.target.checked) {
              props.onEnable(props.mod.key);
            } else {
              props.onDisable(props.mod.key);
            }
          }}
        />
      </td>
      <td
        className="expand"
        onClick={() => props.onSelect(props.mod.key)}
        css={css`
          &:hover {
            text-decoration: underline;
            cursor: pointer;
          }
        `}
      >
        <FlexCol grow>
          <div>
            <b>{modName}</b>
          </div>
          {props.modinfo?.author && (
            <div>
              {t("mods.modOrderTab.table.rows.byAuthor", {
                author: props.modinfo.author,
              })}
            </div>
          )}
        </FlexCol>
      </td>
      <td className="center">
        <div>{props.mod.version}</div>
        {latestVersion && isOutdated && (
          <div
            css={css`
              font-size: 0.8em;
              font-weight: 600;
              color: var(--bs-danger) !important;
            `}
          >
            ({latestVersion})
          </div>
        )}
      </td>
      <td
        className="center"
        css={{
          /*
           * - Needs deployment: Orange, normal
           * - Enabled: Black, normal
           * - Disabled: Gray, italic
           */
          color: needsDeployment
            ? "var(--bs-warning) !important"
            : props.mod.enabled
              ? undefined
              : "gray !important",
          fontStyle:
            !needsDeployment && !props.mod.enabled ? "italic" : undefined,
        }}
      >
        {status}
      </td>
      <td className="center">
        <code>{rootFolder}</code>
      </td>
      <td
        className="center"
        css={{
          /*
           * - Endorsed: green
           * - Abstained: red
           * - Undecided: inherit
           * - Undefined: gray
           */
          color:
            props.modinfo?.endorseStatus === "Endorsed"
              ? "var(--bs-success) !important"
              : props.modinfo?.endorseStatus === "Abstained"
                ? "var(--bs-danger) !important"
                : props.modinfo?.endorseStatus === "Undecided"
                  ? "inherit"
                  : "gray !important",
          fontStyle:
            !needsDeployment && !props.mod.enabled ? "italic" : undefined,
        }}
      >
        {endorsementIcon ? (
          <OverlayTrigger overlay={<Tooltip>{endorsement}</Tooltip>}>
            <FontAwesomeIcon icon={endorsementIcon} aria-label={endorsement} />
          </OverlayTrigger>
        ) : (
          endorsement
        )}
      </td>
      <td className="center">
        <FlexRow gap="8px" css={css`justify-content: flex-end;`}>
          <Button
            variant="outline-primary"
            size="sm"
            onClick={() => props.onUpdateFromFile(props.mod)}
            title={t("mods.modOrderTab.localUpdate.title", {
              mod: props.mod.title,
            })}
          >
            <FontAwesomeIcon icon={faArrowsRotate} />
            &nbsp;{t("mods.modOrderTab.table.rows.updateButton")}
          </Button>
          {isOutdated && (
            <Button
              variant="outline-primary"
              size="sm"
              onClick={() => props.onUpdate(props.mod.key)}
            >
              <FontAwesomeIcon icon={faCloudArrowDown} />
              &nbsp;{t("mods.modOrderTab.detailsPane.nexusmodsGroup")}
            </Button>
          )}
          <Button
            variant="outline-danger"
            size="sm"
            onClick={() => props.onDelete(props.mod.key)}
          >
            <FontAwesomeIcon icon={faTrash} />
            &nbsp;{t("mods.modOrderTab.table.rows.deleteButton")}
          </Button>
        </FlexRow>
      </td>
    </tr>
  );
});

export default function ModTable({
  onUpdateFromFile,
  mods,
  loading,
  profileName,
  profileCount,
  libraryCount,
  showLibrary,
  setShowLibrary,
}: {
  onUpdateFromFile: (mod: ManagedMod) => void;
  mods: ManagedMod[];
  loading: boolean;
  profileName: string | undefined;
  profileCount: number;
  libraryCount: number;
  showLibrary: boolean;
  setShowLibrary: (value: boolean) => void;
}) {
  const { t } = useTranslation();

  const modStates = useModsStore((store) => store.state);
  const setMods = useModsStore((store) => store.setMods);
  const enableMod = useModsStore((store) => store.enableMod);
  const disableMod = useModsStore((store) => store.disableMod);
  const selectedModKey = useModsStore((store) => store.selectedModKey);
  const selectModByKey = useModsStore((store) => store.selectModByKey);

  const showNexusModsTitle = useSettingsStore(
    (store) => store.modManager.showNexusModsTitle,
  );

  const { modinfos, modfiles } = useModinfos();
  const modStateByKey = useMemo(
    () => new Map(modStates.map((state) => [state.key, state])),
    [modStates],
  );

  const [filter, setFilter] = useState("");
  const filteredMods = useMemo(
    () =>
      mods.filter((mod) =>
        mod.title.toLocaleLowerCase().includes(filter.toLocaleLowerCase()),
      ),
    [mods, filter],
  );

  const enabledCount = filteredMods.filter((m) => m.enabled).length;

  const dndParentRef = useRef<HTMLTableSectionElement | null>(null);
  const reorder = useCallback(
    (update: SetStateAction<ManagedMod[]>) => {
      const ordered = typeof update === "function" ? update(mods) : update;
      setMods((all) => mergeModOrder(all, mods, ordered));
    },
    [mods, setMods],
  );
  useDragAndDrop(filteredMods, reorder, dndParentRef, {
    dragHandle: ".drag-handle",
    disabled: !!filter || loading,
  });

  const [focusedModKey, setFocusedModKey] = useState<string | undefined>();
  const [pendingFocusModKey, setPendingFocusModKey] = useState<
    string | undefined
  >();
  const [announcement, setAnnouncement] = useState("");

  const focusModKey = (modKey: string) => {
    setFocusedModKey(modKey);
    const row = Array.from(
      dndParentRef.current?.querySelectorAll<HTMLTableRowElement>(
        "tr[data-mod-key]",
      ) ?? [],
    ).find((row) => row.dataset.modKey === modKey);
    row?.focus({ preventScroll: true });
  };

  useEffect(() => {
    if (!pendingFocusModKey) return;
    setPendingFocusModKey(undefined);
    focusModKey(pendingFocusModKey);
  }, [pendingFocusModKey, mods]);

  const rovingModKey =
    focusedModKey && filteredMods.some((mod) => mod.key === focusedModKey)
      ? focusedModKey
      : filteredMods.at(0)?.key;

  const handleEnableMod = useCallback(
    (modKey: string) => enableMod(modKey),
    [enableMod],
  );
  const handleDisableMod = useCallback(
    (modKey: string) => disableMod(modKey),
    [disableMod],
  );
  const handleSelectMod = useCallback(
    (modKey: string) => selectModByKey(modKey),
    [selectModByKey],
  );
  const handleDeleteMod = useCallback(
    (modKey: string) => modsEventBus.emitDeleteMod(modKey),
    [],
  );
  const handleUpdateMod = useCallback(
    (modKey: string) => modsEventBus.emitNexusModsUpdateMod(modKey),
    [],
  );
  const handleFocusRow = useCallback(
    (modKey: string) => setFocusedModKey(modKey),
    [],
  );

  const moveRow = (mod: ManagedMod, offset: number) => {
    const oldIndex = mods.findIndex((m) => m.key === mod.key);
    const newIndex = oldIndex + offset;
    if (newIndex < 0 || newIndex >= mods.length) return;
    const next = [...mods];
    [next[oldIndex], next[newIndex]] = [next[newIndex], next[oldIndex]];
    reorder(next);
    setAnnouncement(
      t(
        offset < 0
          ? "mods.modOrderTab.table.aria.modMovedUp"
          : "mods.modOrderTab.table.aria.modMovedDown",
        { title: mod.title, position: newIndex + 1 },
      ),
    );
    setPendingFocusModKey(mod.key);
  };

  const handleTabKeyDown = (
    ev: React.KeyboardEvent<HTMLTableSectionElement>,
  ) => {
    if (!(ev.target instanceof HTMLElement)) return;
    const row = ev.target.closest("tr[data-mod-key]");
    if (!(row instanceof HTMLTableRowElement)) return;
    const modKey = row.dataset.modKey;
    if (!modKey) return;
    const visibleIndex = filteredMods.findIndex((mod) => mod.key === modKey);
    if (visibleIndex < 0) return;

    if (ev.target instanceof HTMLButtonElement && !ev.shiftKey) {
      const nextMod = filteredMods.at(visibleIndex + 1);
      if (nextMod) {
        ev.preventDefault();
        focusModKey(nextMod.key);
      }
      return;
    }

    if (ev.target instanceof HTMLInputElement && ev.shiftKey) {
      ev.preventDefault();
      focusModKey(modKey);
    }
  };

  const handleKeyDown = (ev: React.KeyboardEvent<HTMLTableSectionElement>) => {
    if (ev.key === "Tab") handleTabKeyDown(ev);
    if (!(ev.target instanceof HTMLTableRowElement)) return;
    const modKey = ev.target.dataset.modKey;
    if (!modKey) return;
    const visibleIndex = filteredMods.findIndex((mod) => mod.key === modKey);
    const mod = filteredMods.at(visibleIndex);
    if (!mod) return;

    if (ev.key === "ArrowUp" || ev.key === "ArrowDown") {
      const offset = ev.key === "ArrowUp" ? -1 : 1;
      if (ev.altKey && filter) return;
      ev.preventDefault();
      if (ev.altKey) {
        moveRow(mod, offset);
      } else {
        const nextMod = filteredMods.at(visibleIndex + offset);
        if (nextMod) focusModKey(nextMod.key);
      }
      return;
    }

    if (ev.key === "Home" || ev.key === "End") {
      ev.preventDefault();
      const targetMod =
        ev.key === "Home" ? filteredMods.at(0) : filteredMods.at(-1);
      if (targetMod) focusModKey(targetMod.key);
      return;
    }

    if (ev.key === "Enter" || ev.key === " ") {
      ev.preventDefault();
      selectModByKey(modKey);
      return;
    }

    if (ev.key === "Delete" || ev.key === "Backspace") {
      ev.preventDefault();
      modsEventBus.emitDeleteMod(modKey);
    }
  };

  return (
    <FlexCol grow css={css`overflow-x: auto;`}>
      {profileName && (
        <div
          className="d-flex align-items-center gap-1 px-2 pt-2"
          role="group"
          aria-label={t("modProfiles.view")}
        >
          {([false, true] as const).map((library) => (
            <button
              type="button"
              key={String(library)}
              css={scopeButton}
              aria-pressed={showLibrary === library}
              onClick={() => setShowLibrary(library)}
            >
              {t(library ? "modProfiles.allMods" : "modProfiles.profileMods")}{" "}
              <span>{library ? libraryCount : profileCount}</span>
            </button>
          ))}
        </div>
      )}
      <FlexRow
        fullWidth
        center
        gap="5px"
        css={css`
          padding: 5px;
          & input {
            font-size: 0.8em;
          }
        `}
      >
        {/* Search row */}
        <FlexCol css={css`padding: 0 8px;`}>
          <FontAwesomeIcon icon={faSearch} />
        </FlexCol>
        <InputGroup>
          <Entry
            value={filter}
            onChange={setFilter}
            placeholder={t("mods.modOrderTab.searchForMod")}
          />
          {filter && (
            <Button variant="outline-danger" onClick={() => setFilter("")}>
              <FontAwesomeIcon icon={faX} />
            </Button>
          )}
        </InputGroup>
      </FlexRow>
      <span aria-live="polite" className="visually-hidden">
        {announcement}
      </span>
      <Table
        hover
        size="sm"
        css={css`
          white-space: nowrap;
          & td, & th {
            padding: 5px 10px;
            vertical-align: middle;
          }
          & td.center, & th.center {
            text-align: center;
          }
          & td.expand, & th.expand {
            width: 100%;
          }
          & tr:hover td, & tr.selected td {
            background-color: var(--bs-table-hover-bg);
          }
          & tr:focus-visible {
            outline: none;
          }
          & tr:focus-visible td {
            box-shadow: inset 0 2px 0 0 var(--bs-primary),
              inset 0 -2px 0 0 var(--bs-primary);
          }
          & tr:focus-visible td:first-of-type {
            box-shadow: inset 2px 0 0 0 var(--bs-primary),
              inset 0 2px 0 0 var(--bs-primary),
              inset 0 -2px 0 0 var(--bs-primary);
          }
          & tr:focus-visible td:last-of-type {
            box-shadow: inset -2px 0 0 0 var(--bs-primary),
              inset 0 2px 0 0 var(--bs-primary),
              inset 0 -2px 0 0 var(--bs-primary);
          }
        `}
      >
        <thead
          css={css`
            th:nth-of-type(n+3) {
              font-weight: 600;
              font-size: 0.8em;
              opacity: 0.6;
            }
          `}
        >
          <tr>
            <th></th>
            <th>
              <Form.Check
                aria-label={t("modProfiles.toggleVisible")}
                disabled={!filteredMods.length}
                checked={
                  filteredMods.length > 0 &&
                  enabledCount === filteredMods.length
                }
                ref={(el) => {
                  if (el)
                    el.indeterminate =
                      enabledCount > 0 && enabledCount < filteredMods.length;
                }}
                onChange={(ev) => {
                  const enabled = ev.target.checked;
                  const visibleKeys = new Set(filteredMods.map((m) => m.key));
                  setMods((all) =>
                    all.map((m) =>
                      visibleKeys.has(m.key) && m.enabled !== enabled
                        ? { ...m, enabled }
                        : m,
                    ),
                  );
                }}
              />
            </th>
            <th className="expand">
              {t("mods.modOrderTab.table.header.modName")}
            </th>
            <th className="center">
              {t("mods.modOrderTab.table.header.version")}
            </th>
            <th className="center">
              {t("mods.modOrderTab.table.header.status")}
            </th>
            <th className="center">
              {t("mods.modOrderTab.table.header.rootFolder")}
            </th>
            <th className="center">
              {t("mods.modOrderTab.table.header.endorsement")}
            </th>
            <th className="center">
              {t("mods.modOrderTab.table.header.actions")}
            </th>
          </tr>
        </thead>
        <tbody ref={dndParentRef} onKeyDown={handleKeyDown}>
          {filteredMods.map((mod) => (
            <ModTableRow
              key={mod.key}
              mod={mod}
              state={modStateByKey.get(mod.key)}
              modinfo={modinfos.get(mod)}
              modfile={modfiles.get(mod)}
              selected={selectedModKey === mod.key}
              focused={mod.key === rovingModKey}
              showNexusModsTitle={showNexusModsTitle}
              onEnable={handleEnableMod}
              onDisable={handleDisableMod}
              onSelect={handleSelectMod}
              onDelete={handleDeleteMod}
              onUpdate={handleUpdateMod}
              onUpdateFromFile={onUpdateFromFile}
              onFocusRow={handleFocusRow}
            />
          ))}
        </tbody>
      </Table>
      {!filteredMods.length && (
        <p className="text-center text-body-secondary small my-3">
          {t(
            loading
              ? "common.loading"
              : filter
                ? "modProfiles.noMatches"
                : "modProfiles.emptyView",
          )}
        </p>
      )}
    </FlexCol>
  );
}
