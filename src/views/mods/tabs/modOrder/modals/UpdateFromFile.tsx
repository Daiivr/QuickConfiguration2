import {
  commands,
  type ManagedMod,
  type ModProfileCatalog,
} from "@/commands/bindings";
import { isAnyError } from "@/commands/errors";
import { errorModal, loadingModal, openModal } from "@/hooks/useModal";
import { type ModalComponentProps } from "@/stores/modals";
import { modsStoreSync, updateModsStore } from "@/stores/mods";
import { useProfilesStore } from "@/stores/profiles";
import {
  useResourceListStore,
  resourceListStoreSync,
} from "@/stores/resourceList";
import { useSettingsStore } from "@/stores/settings";
import { useToastsStore } from "@/stores/toasts";
import { basename } from "@tauri-apps/api/path";
import { open } from "@tauri-apps/plugin-dialog";
import { useCallback, useRef, useState } from "react";
import { Button, Form, Modal } from "react-bootstrap";
import { useTranslation } from "react-i18next";

interface UpdateDetails {
  title: string;
  file: string;
}

function ReviewUpdate({
  data,
  isOpen,
  close,
  cancel,
}: ModalComponentProps<UpdateDetails, string>) {
  const { t } = useTranslation();
  const [version, setVersion] = useState(
    () =>
      data.file.match(
        /(?:^|[ _-])v?(\d+(?:\.\d+)+)(?=[ _-]|\.(?:zip|rar|7z|tar|ba2)$)/i,
      )?.[1] ?? "",
  );
  return (
    <Modal show={isOpen} onHide={cancel} centered>
      <Modal.Header closeButton>
        <Modal.Title>
          {t("mods.modOrderTab.localUpdate.title", { mod: data.title })}
        </Modal.Title>
      </Modal.Header>
      <Modal.Body>
        <p className="text-break fw-bold">{data.file}</p>
        <p>{t("mods.modOrderTab.localUpdate.description")}</p>
        <Form.Group controlId="replacement-version">
          <Form.Label>{t("mods.modOrderTab.localUpdate.version")}</Form.Label>
          <Form.Control
            value={version}
            onChange={(ev) => setVersion(ev.target.value)}
          />
        </Form.Group>
      </Modal.Body>
      <Modal.Footer>
        <Button variant="secondary" onClick={cancel}>
          {t("common.cancel")}
        </Button>
        <Button onClick={() => close(version.trim())}>
          {t("mods.modOrderTab.localUpdate.apply")}
        </Button>
      </Modal.Footer>
    </Modal>
  );
}

export function useUpdateFromFile(
  setCatalog: (catalog: ModProfileCatalog) => void,
) {
  const { t } = useTranslation();
  const busy = useRef(false);
  return useCallback(
    async (mod: ManagedMod) => {
      const game = useProfilesStore.getState().getSelectedProfile();
      if (!game || busy.current) return;
      busy.current = true;
      const progress = loadingModal();
      try {
        const filePath = await open({
          directory: false,
          multiple: false,
          title: t("mods.modOrderTab.localUpdate.title", { mod: mod.title }),
        });
        if (!filePath) return;
        const version = await openModal(ReviewUpdate, {
          title: mod.title,
          file: await basename(filePath),
        });
        if (version === undefined) return;
        if (useProfilesStore.getState().getSelectedProfile() !== game)
          throw new Error(t("mods.modOrderTab.localUpdate.gameChanged"));
        progress.open({
          label: t("mods.modOrderTab.localUpdate.progress", { mod: mod.title }),
        });
        await modsStoreSync.flushSave();
        await resourceListStoreSync.flushSave();
        const error =
          modsStoreSync.getSaveState().error ||
          resourceListStoreSync.getSaveState().error;
        if (error) throw error;
        const settings = useSettingsStore.getState();
        const [catalog, managed, resources] = await commands.updateModFromFile(
          game,
          mod.key,
          filePath,
          version,
          settings.modManager,
          settings.bypassIniReadonly,
        );
        updateModsStore({ type: "updated-all", message: managed });
        useResourceListStore.getState().setResources(resources);
        resourceListStoreSync.cancelSave();
        setCatalog(catalog);
        useToastsStore
          .getState()
          .addToast(
            t("mods.modOrderTab.localUpdate.done"),
            mod.title,
            "success",
          );
      } catch (error) {
        await progress.close();
        await errorModal({ reason: isAnyError(error) ? error : String(error) });
      } finally {
        busy.current = false;
        await progress.close();
      }
    },
    [setCatalog, t],
  );
}
