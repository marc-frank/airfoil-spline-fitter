// Files and folders for the browser version through the File System Access
// API (Chrome and Edge; elsewhere `supported` is false and the app falls back
// to the file picker and downloads). Used from crates/spline-fitter-gui/src/web.rs.
//
// Every file or folder the user picks gets an id; its handle is kept in
// IndexedDB under that id, so Save writes back to the opened file and the
// recent files reopen after a reload (the browser asks for permission again).
(() => {
  // The app's shortcuts are the app's: the browser does not act on them
  // too. Ctrl+R shows the fit report, where the browser would reload the
  // page and with it lose the session; Ctrl+E exports, Ctrl+B is the
  // sidebar, Ctrl+Shift+E the explorer, Ctrl+Shift+O opens a project,
  // Ctrl+F reaches the log's filter (where the browser would open its Find
  // bar and take the keys). (Ctrl+O and Ctrl+S are kept from it by the
  // toolkit. Ctrl+N and Ctrl+Shift+N are the browser's alone: no page is
  // told of them.) F1 opens the app's Keyboard shortcuts, where the browser
  // would open its own help in a new tab. F6 gives the keys to the profile,
  // then the trace, where the browser would move the focus to its address
  // bar and the arrows with it.
  const OWN = { r: [false], e: [false, true], b: [false], o: [true], f: [false] };
  window.addEventListener(
    "keydown",
    (event) => {
      const shifts = OWN[event.key.toLowerCase()];
      if ((event.ctrlKey || event.metaKey) && !event.altKey && shifts && shifts.includes(event.shiftKey)) {
        event.preventDefault();
      }
      if ((event.key === "F1" || event.key === "F6") && !(event.ctrlKey || event.metaKey || event.altKey || event.shiftKey)) {
        event.preventDefault();
      }
    },
    { capture: true },
  );

  const DB = "airfoil-spline-fitter";
  const STORE = "handles";

  function db() {
    return new Promise((resolve, reject) => {
      const open = indexedDB.open(DB, 1);
      open.onupgradeneeded = () => open.result.createObjectStore(STORE);
      open.onsuccess = () => resolve(open.result);
      open.onerror = () => reject(open.error);
    });
  }

  async function keep(handle) {
    const id = Math.random().toString(36).slice(2, 10);
    const d = await db();
    await new Promise((resolve, reject) => {
      const tx = d.transaction(STORE, "readwrite");
      tx.objectStore(STORE).put(handle, id);
      tx.oncomplete = resolve;
      tx.onerror = () => reject(tx.error);
    });
    return id;
  }

  async function handle(id) {
    const d = await db();
    return new Promise((resolve, reject) => {
      const get = d.transaction(STORE).objectStore(STORE).get(id);
      get.onsuccess = () => resolve(get.result || null);
      get.onerror = () => reject(get.error);
    });
  }

  async function permitted(h, mode) {
    const options = { mode };
    if ((await h.queryPermission(options)) === "granted") return true;
    return (await h.requestPermission(options)) === "granted";
  }

  function types(description, extensions) {
    return [{ description, accept: { "application/octet-stream": extensions.map((e) => "." + e) } }];
  }

  async function read(id, h) {
    const file = await h.getFile();
    return { id, name: file.name, bytes: new Uint8Array(await file.arrayBuffer()) };
  }

  async function write(h, text) {
    const w = await h.createWritable();
    await w.write(text);
    await w.close();
  }

  // An aborted picker answers null; other failures reject with their message.
  const quiet = (e) => {
    if (e && e.name === "AbortError") return null;
    throw String((e && e.message) || e);
  };

  const supported = () => typeof window.showOpenFilePicker === "function";

  // An airfoil file of a folder: .dat, not a spline file (as the desktop
  // app and spline_fitter::batch::is_airfoil_file take them).
  const isAirfoil = (name) => {
    const lower = name.toLowerCase();
    return lower.endsWith(".dat") && !lower.includes(".spline.");
  };

  // The airfoil files of a picked folder (not its subfolders): [[name, bytes], ...].
  async function airfoilsIn(folder) {
    const files = [];
    for await (const [name, h] of folder.entries()) {
      if (h.kind === "file" && isAirfoil(name)) files.push([name, new Uint8Array(await (await h.getFile()).arrayBuffer())]);
    }
    return files;
  }

  // Folders dropped on the page. egui hands the app the dropped files
  // alone, a folder among them as a file that cannot be read; what is in a
  // folder can be reached only during the drop event, so each folder of a
  // drop is read here as it is dropped (before egui's own listener, on the
  // canvas), and the app takes them with the files (takeDroppedFolders):
  // [[name, promise of [[name, bytes], ...]], ...].
  let droppedFolders = [];

  async function airfoilsOfEntry(folder) {
    const reader = folder.createReader();
    const entries = [];
    for (;;) {
      const batch = await new Promise((resolve, reject) => reader.readEntries(resolve, reject));
      if (!batch.length) break;
      entries.push(...batch.filter((e) => e.isFile && isAirfoil(e.name)));
    }
    const files = [];
    for (const e of entries) {
      const file = await new Promise((resolve, reject) => e.file(resolve, reject));
      files.push([e.name, new Uint8Array(await file.arrayBuffer())]);
    }
    return files;
  }

  window.addEventListener(
    "drop",
    (event) => {
      droppedFolders = [];
      const items = event.dataTransfer ? event.dataTransfer.items : null;
      if (!items) return;
      for (let i = 0; i < items.length; i += 1) {
        const item = items[i];
        const entry = item.kind === "file" && typeof item.webkitGetAsEntry === "function" ? item.webkitGetAsEntry() : null;
        if (entry && entry.isDirectory) {
          const read = airfoilsOfEntry(entry).catch((e) => {
            throw String((e && e.message) || e);
          });
          // A drop the app does not take (a fit runs) leaves no unhandled failure.
          read.catch(() => {});
          droppedFolders.push([entry.name, read]);
        }
      }
    },
    { capture: true },
  );

  // The project's file being saved a chunk at a time, by token (beginSave,
  // writeChunk, saveWaiting, endSave, abortSave). A save to a file chains
  // its writes on the promise of the file's writable stream, so the chunks
  // may come while the picker is still open; `waiting` counts the bytes not
  // yet taken, and the app stops writing while there are many. The stream
  // takes the file's place only when it is closed, and an aborted one leaves
  // a file saved over as it was. A file chosen in the save picker is another
  // matter: Chrome and Edge empty it (or make it) as soon as it is chosen,
  // so a save there that does not end leaves it empty, and says so
  // (`emptied`, its name). A save without a picker gathers the chunks as the
  // parts of a download. `state` is "" while the save goes on, "cancelled"
  // after the picker was cancelled or the save given up, or why it failed.
  const saves = new Map();
  let lastToken = 0;

  function stop(save, e) {
    if (!save.state) save.state = e && e.name === "AbortError" ? "cancelled" : String((e && e.message) || e);
    return null;
  }

  // What is said of a file the save picker chose, once its save did not end.
  const leftEmpty = (save) =>
    save.emptied ? `${save.emptied} is left empty: the browser empties a file as soon as it is chosen to save to.` : "";

  // Hands a download to the browser. The address of its data is let go a
  // minute later, not at once: a large file may not have started by then.
  function download(name, parts) {
    const url = URL.createObjectURL(new Blob(parts, { type: "application/octet-stream" }));
    const a = document.createElement("a");
    a.href = url;
    a.download = name;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 60000);
  }

  window.splineFitterFiles = {
    supported,

    // Begins a save: over the file `id` (picked before), else to the place
    // the picker asks for now, else, where there is no picker, as the
    // download `name`. Answers its token at once.
    beginSave: (id, name, description, extensions) => {
      const save = { state: "", id: null, name, parts: null, chain: null, waiting: 0, emptied: "" };
      if (id) {
        save.chain = handle(id).then(async (h) => {
          if (!h || !(await permitted(h, "readwrite"))) throw "the browser did not allow writing " + name;
          save.id = id;
          save.name = h.name;
          return h.createWritable();
        });
      } else if (supported()) {
        // Shown first, while the click that asked still lets a page show it.
        // A save given up while it was open does not keep the file chosen.
        save.chain = window
          .showSaveFilePicker({ id: "airfoils", suggestedName: name, types: types(description, extensions) })
          .then(async (h) => {
            save.emptied = h.name;
            if (save.state) return null;
            save.id = await keep(h);
            save.name = h.name;
            return h.createWritable();
          });
      } else {
        save.parts = [];
      }
      if (save.chain) save.chain = save.chain.catch((e) => stop(save, e));
      lastToken += 1;
      saves.set(lastToken, save);
      return lastToken;
    },

    // Takes the next chunk: the bytes that wait for the file with it (0 for
    // a download, whose parts take them at once), false when the save was
    // cancelled (the chunk goes nowhere), or why it failed.
    writeChunk: (token, bytes) => {
      const save = saves.get(token);
      if (!save || save.state === "cancelled") return false;
      if (save.state) return save.state;
      if (save.parts) {
        save.parts.push(bytes);
        return 0;
      }
      save.waiting += bytes.length;
      save.chain = save.chain.then(async (w) => {
        try {
          if (!w) return null;
          await w.write(bytes);
          return w;
        } catch (e) {
          stop(save, e);
          await w.abort().catch(() => {});
          return null;
        } finally {
          save.waiting -= bytes.length;
        }
      });
      return save.waiting;
    },

    // The bytes that still wait for the file (none once the save ended).
    saveWaiting: (token) => {
      const save = saves.get(token);
      return save ? save.waiting : 0;
    },

    // Ends a save: { id, name } once the file is written (at once for a
    // download, with an empty id), null when the picker was cancelled; a
    // failure rejects with its message.
    endSave: (token) => {
      const save = saves.get(token);
      saves.delete(token);
      if (!save) return Promise.resolve(null);
      if (save.parts) {
        download(save.name, save.parts);
        return Promise.resolve({ id: "", name: save.name });
      }
      // Why it failed, and what is left of a file the picker chose.
      const failed = (why) => {
        const note = leftEmpty(save);
        return note ? `${why.replace(/\.?$/, ".")} ${note}` : why;
      };
      return save.chain.then(async (w) => {
        if (!w) {
          if (save.state === "cancelled") return null;
          throw failed(save.state);
        }
        try {
          await w.close();
        } catch (e) {
          throw failed(String((e && e.message) || e));
        }
        return { id: save.id, name: save.name };
      });
    },

    // Gives a save up: a file saved over stays as it was. Answers, once the
    // picker has answered, what to say of a file it chose (left empty), or
    // null.
    abortSave: (token) => {
      const save = saves.get(token);
      saves.delete(token);
      if (!save) return Promise.resolve(null);
      if (!save.state) save.state = "cancelled";
      if (!save.chain) return Promise.resolve(null);
      return save.chain
        .then((w) => w && w.abort())
        .catch(() => {})
        .then(() => leftEmpty(save) || null);
    },

    // { id, name, bytes } or null.
    open: (description, extensions) =>
      window
        .showOpenFilePicker({ id: "airfoils", types: types(description, extensions) })
        .then(async ([h]) => read(await keep(h), h))
        .catch(quiet),

    // Several files: [{ id, name, bytes }, ...] or null.
    openMany: (description, extensions) =>
      window
        .showOpenFilePicker({ id: "airfoils", multiple: true, types: types(description, extensions) })
        .then(async (handles) => {
          const files = [];
          for (const h of handles) files.push(await read(await keep(h), h));
          return files;
        })
        .catch(quiet),

    // A folder of airfoils: { name, files: [[name, bytes], ...] } (its
    // airfoil files, not its subfolders') or null.
    openFolder: () =>
      window
        .showDirectoryPicker({ id: "airfoils", mode: "read" })
        .then(async (h) => ({ name: h.name, files: await airfoilsIn(h) }))
        .catch(quiet),

    // The folders of the last drop, read as it happened; taken once.
    takeDroppedFolders: () => {
      const folders = droppedFolders;
      droppedFolders = [];
      return folders;
    },

    // The file of a recent-files entry: { id, name, bytes } or null.
    reopen: async (id) => {
      const h = await handle(id);
      if (!h || !(await permitted(h, "read"))) return null;
      return read(id, h).catch(() => null);
    },

    // Asks for a place and writes there: { id, name } or null.
    saveAs: (suggestedName, description, extensions, text) =>
      window
        .showSaveFilePicker({ id: "airfoils", suggestedName, types: types(description, extensions) })
        .then(async (h) => {
          await write(h, text);
          return { id: await keep(h), name: h.name };
        })
        .catch(quiet),

    // { id, name } or null.
    pickFolder: () =>
      window
        .showDirectoryPicker({ id: "batch", mode: "readwrite" })
        .then(async (h) => ({ id: await keep(h), name: h.name }))
        .catch(quiet),

    // A batch: { sources: [[name, bytes], ...], existing: [name, ...] } (the
    // source folder's .dat files that are not spline files, and every name
    // in the target folder).
    readBatch: async (sourceId, targetId) => {
      const source = await handle(sourceId);
      const target = await handle(targetId);
      if (!source || !target || !(await permitted(source, "read")) || !(await permitted(target, "readwrite"))) {
        throw "The browser did not allow access to the folders";
      }
      const sources = [];
      for await (const [name, h] of source.entries()) {
        const lower = name.toLowerCase();
        if (h.kind === "file" && lower.endsWith(".dat") && !lower.includes(".spline.")) {
          sources.push([name, new Uint8Array(await (await h.getFile()).arrayBuffer())]);
        }
      }
      const existing = [];
      for await (const name of target.keys()) existing.push(name);
      return { sources, existing };
    },

    // The names a batch would read and the names already in its target,
    // without reading the files: the Batch convert dialog's summary.
    listBatch: async (sourceId, targetId) => {
      const source = await handle(sourceId);
      const target = await handle(targetId);
      if (!source || !target || !(await permitted(source, "read")) || !(await permitted(target, "read"))) {
        throw "The browser did not allow access to the folders";
      }
      const sources = [];
      for await (const [name, h] of source.entries()) {
        if (h.kind === "file") sources.push(name);
      }
      const existing = [];
      for await (const name of target.keys()) existing.push(name);
      return { sources, existing };
    },

    // Writes a file into a folder picked before.
    writeInFolder: async (folderId, name, text) => {
      const folder = await handle(folderId);
      if (!folder || !(await permitted(folder, "readwrite"))) throw "The browser did not allow writing to the folder";
      await write(await folder.getFileHandle(name, { create: true }), text);
    },
  };
})();
