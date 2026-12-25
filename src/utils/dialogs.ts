import { invoke } from '@tauri-apps/api/core';
import { ask, open, save } from '@tauri-apps/plugin-dialog';
import { getFileName, hasExtension } from '../types';

/** Ouvre le choix de fichiers et rend toujours une liste, vide si on annule. */
export async function chooseFiles(name: string, extensions: string[]): Promise<string[]> {
  const paths = await open({
    multiple: true,
    filters: [{ name, extensions: extensions.map((extension) => extension.slice(1)) }],
  });
  return paths ?? [];
}

/** Demande où enregistrer, en ajoutant l'extension si le nom n'en a pas une acceptée. */
export async function chooseSavePath(
  name: string,
  extension: string,
  defaultPath: string,
  acceptedExtensions: string[] = [extension]
): Promise<string | null> {
  const path = await save({ filters: [{ name, extensions: [extension] }], defaultPath });
  if (!path || hasExtension(path, acceptedExtensions.map((accepted) => `.${accepted}`))) return path;

  // La fenêtre du système n'a pas vu ce nom-là : à nous de prévenir avant de remplacer
  const completePath = `${path}.${extension}`;
  if (await invoke<boolean>('path_exists', { path: completePath })) {
    const replace = await ask(`« ${getFileName(completePath)} » existe déjà. Le remplacer ?`, {
      title: 'Video-Musique',
      kind: 'warning',
      okLabel: 'Remplacer',
      cancelLabel: 'Annuler',
    });
    if (!replace) return null;
  }
  return completePath;
}

/** Demande confirmation avant de perdre quelque chose. */
export function confirmLoss(message: string, okLabel: string): Promise<boolean> {
  return ask(message, {
    title: 'Video-Musique',
    kind: 'warning',
    okLabel,
    cancelLabel: 'Annuler',
  });
}
