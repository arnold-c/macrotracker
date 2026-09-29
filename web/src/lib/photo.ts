// Images are transient: upload to the proposal endpoint, never store them in browser storage.
export function readPhoto(file: File): Promise<string> {
  if (!['image/jpeg', 'image/png', 'image/webp'].includes(file.type) || file.size > 6_000_000 || !file.size)
    return Promise.reject(new Error('Choose a JPEG, PNG or WebP photo under 6 MB.'));
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(new Error('Could not read photo'));
    reader.onload = () => resolve(String(reader.result));
    reader.readAsDataURL(file);
  });
}
