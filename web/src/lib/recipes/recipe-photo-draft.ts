// Cookbook photos can exceed sessionStorage's quota. Keep them in IndexedDB
// only while navigating through Describe; saved photos belong to the recipe.
import { privateOwner } from '../accounts/private-owner';
function photoStore(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open('recipe-photo-drafts', 1);
    request.onupgradeneeded = () => request.result.createObjectStore('photos');
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
    request.onblocked = () =>
      reject(new Error('Could not open recipe photo storage'));
  });
}

export async function clearRecipePhotos(): Promise<void> {
  const database = await photoStore();
  try {
    await new Promise<void>((resolve, reject) => {
      const transaction = database.transaction('photos', 'readwrite');
      transaction.objectStore('photos').clear();
      transaction.oncomplete = () => resolve();
      transaction.onabort = () => reject(transaction.error);
      transaction.onerror = () => reject(transaction.error);
    });
  } finally {
    database.close();
  }
}

export async function storeRecipePhoto(image: string): Promise<string> {
  const owner = privateOwner();
  if (!owner) throw new Error('Sign in before storing a recipe photo.');
  const database = await photoStore();
  const key = crypto.randomUUID();
  try {
    await new Promise<void>((resolve, reject) => {
      const transaction = database.transaction('photos', 'readwrite');
      const store = transaction.objectStore('photos');
      // Expire abandoned drafts without touching other tabs' recent photos.
      const cursor = store.openCursor();
      cursor.onsuccess = () => {
        const row = cursor.result;
        if (!row) return;
        if (row.value.createdAt < Date.now() - 86_400_000) row.delete();
        row.continue();
      };
      store.put({ image, owner, createdAt: Date.now() }, key);
      transaction.oncomplete = () => resolve();
      transaction.onabort = () => reject(transaction.error);
      transaction.onerror = () => reject(transaction.error);
    });
    return key;
  } finally {
    database.close();
  }
}

export async function takeRecipePhoto(key: string): Promise<string> {
  const owner = privateOwner();
  if (!owner) throw new Error('Sign in before opening a recipe photo.');
  const database = await photoStore();
  try {
    return await new Promise<string>((resolve, reject) => {
      const transaction = database.transaction('photos', 'readwrite');
      const store = transaction.objectStore('photos');
      const request = store.get(key);
      store.delete(key);
      transaction.oncomplete = () =>
        request.result?.image && request.result.owner === owner
          ? resolve(request.result.image)
          : reject(
              new Error(
                'The original recipe photo draft is missing. Import the photo again.',
              ),
            );
      transaction.onabort = () => reject(transaction.error);
      transaction.onerror = () => reject(transaction.error);
    });
  } finally {
    database.close();
  }
}
