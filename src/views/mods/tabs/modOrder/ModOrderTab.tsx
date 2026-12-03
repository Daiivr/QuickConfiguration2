import { ModProfileCatalog } from "@/commands/bindings";
import { useProfilesStore } from "@/stores/profiles";
import { useMemo, useState } from "react";
import { FlexRow } from "@/components/common";
import { useModsStore } from "@/stores/mods";
import { css } from "@emotion/react";
import { faCaretLeft, faCaretRight } from "@fortawesome/free-solid-svg-icons";
import { FontAwesomeIcon } from "@fortawesome/react-fontawesome";
import { atom, useAtom } from "jotai";
import { Button } from "react-bootstrap";
import { useTranslation } from "react-i18next";
import useModOrderModals from "./modals/useModOrderModals";
import ModDetails from "./ModDetails";
import ModProfiles from "./ModProfiles";
import { useUpdateFromFile } from "./modals/UpdateFromFile";
import ModTable from "./ModTable";
import StatusRow from "./StatusRow";
import ToolRow from "./ToolRow";

/** Controls whether the details side panel is shown */
const showDetailsAtom = atom(true);

export default function ModOrderTab() {
  const game = useProfilesStore((s) => s.getSelectedProfile());
  return <ModOrderContent key={JSON.stringify([game?.key, game?.modsPath])} />;
}

function ModOrderContent() {
  const [catalog, setCatalog] = useState<ModProfileCatalog | null>();
  const [showLibrary, setShowLibrary] = useState(false);
  const active = catalog?.profiles.find((p) => p.id === catalog.active);
  const { t } = useTranslation();

  const mods = useModsStore((store) => store.mods);
  const profileMods = useMemo(
    () =>
      active
        ? mods.filter((m) => m.enabled && Object.hasOwn(active.selected, m.key))
        : mods,
    [active, mods],
  );
  const shown = active && !showLibrary ? profileMods : mods;
  const selectedKey = useModsStore((s) => s.selectedModKey);
  const hasSelection =
    !!selectedKey && shown.some((m) => m.key === selectedKey);
  const [showDetails, setShowDetails] = useAtom(showDetailsAtom);

  useModOrderModals();
  const updateFromFile = useUpdateFromFile(setCatalog);

  return (
    <>
      <ModProfiles
        catalog={catalog}
        setCatalog={setCatalog}
        onActivate={() => setShowLibrary(false)}
      />
      <ToolRow />
      <FlexRow grow css={css`min-height: 0;`}>
        <ModTable
          onUpdateFromFile={updateFromFile}
          mods={shown}
          loading={catalog === undefined}
          profileName={active?.name}
          profileCount={profileMods.length}
          libraryCount={mods.length}
          showLibrary={showLibrary}
          setShowLibrary={setShowLibrary}
        />
        {hasSelection && (
          <Button
            onClick={() => setShowDetails((value) => !value)}
            title={
              showDetails
                ? t("mods.modOrderTab.detailsPane.collapseSidePanel")
                : t("mods.modOrderTab.detailsPane.expandSidePanel")
            }
            aria-pressed={showDetails}
            variant="secondary"
            css={css`
              border-radius: 0;
              width: 24px;
              padding: 0;
            `}
          >
            {showDetails ? (
              <FontAwesomeIcon icon={faCaretRight} />
            ) : (
              <FontAwesomeIcon icon={faCaretLeft} />
            )}
          </Button>
        )}
        {showDetails && hasSelection && <ModDetails />}
      </FlexRow>
      <StatusRow mods={shown} profileView={!!active && !showLibrary} />
    </>
  );
}
