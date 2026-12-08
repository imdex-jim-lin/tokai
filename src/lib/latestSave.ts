/**
 * Saves edits one after another, so the file ends on the newest edit, and
 * shows only what the newest edit returned, so an older reply cannot undo a
 * newer edit on screen. A failed newest save shows the last saved value.
 */
export function latestSave<T>(
  save: (value: T) => Promise<T>,
  show: (value: T) => void,
  onError: (err: unknown) => void,
) {
  let seq = 0;
  let queue: Promise<unknown> = Promise.resolve();
  let saved: T | undefined;
  return function edit(next: T, previous: T): Promise<void> {
    const id = ++seq;
    if (saved === undefined) saved = previous;
    show(next);
    const run = queue.then(async () => {
      try {
        const value = await save(next);
        saved = value;
        if (id === seq) show(value);
      } catch (err) {
        if (id === seq) {
          show(saved as T);
          onError(err);
        }
      }
    });
    queue = run;
    return run;
  };
}
