package com.akaomi.femheaven;

import android.app.Activity;
import android.content.ContentResolver;
import android.content.ContentUris;
import android.content.ContentValues;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.net.Uri;
import android.os.Build;
import android.os.Environment;
import android.provider.MediaStore;
import android.util.Size;

import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.List;

/**
 * Puente para lo que el código nativo no puede hacer cómodo con JNI:
 * leer la galería de fotos del teléfono (MediaStore) y escribir/leer las
 * copias de seguridad en Descargas/FemHeaven (MediaStore Downloads).
 * Todo pesado se llama desde hilos de Rust, no del hilo de interfaz.
 */
public final class Puente {
    private static final String PERMISO_33 = "android.permission.READ_MEDIA_IMAGES";
    private static final String PERMISO_ANTES = "android.permission.READ_EXTERNAL_STORAGE";

    private static String permisoFotos() {
        return Build.VERSION.SDK_INT >= 33 ? PERMISO_33 : PERMISO_ANTES;
    }

    public static boolean tienePermisoFotos(Activity act) {
        try {
            return act.checkSelfPermission(permisoFotos())
                    == PackageManager.PERMISSION_GRANTED;
        } catch (Throwable t) {
            return false;
        }
    }

    /** Pide el permiso de fotos en el hilo de interfaz. */
    public static void pedirPermisoFotos(final Activity act) {
        act.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                try {
                    act.requestPermissions(new String[]{permisoFotos()}, 7301);
                } catch (Throwable t) {
                    // sin permiso no hay galería; la hoja lo dice
                }
            }
        });
    }

    /** IDs de las fotos más recientes (hasta `max`). */
    public static long[] fotos(Activity act, int max) {
        List<Long> ids = new ArrayList<Long>();
        if (!tienePermisoFotos(act)) {
            return new long[0];
        }
        Cursor c = null;
        try {
            ContentResolver res = act.getContentResolver();
            c = res.query(
                    MediaStore.Images.Media.EXTERNAL_CONTENT_URI,
                    new String[]{MediaStore.Images.Media._ID},
                    null,
                    null,
                    MediaStore.Images.Media.DATE_ADDED + " DESC");
            while (c != null && c.moveToNext() && ids.size() < max) {
                ids.add(c.getLong(0));
            }
        } catch (Throwable t) {
            // devolvemos lo que haya
        } finally {
            if (c != null) {
                try { c.close(); } catch (Throwable t) { }
            }
        }
        long[] out = new long[ids.size()];
        for (int i = 0; i < out.length; i++) {
            out[i] = ids.get(i);
        }
        return out;
    }

    /** Crea una miniatura cuadrada (JPEG) de la foto `id` en `destino`. */
    public static boolean miniatura(Activity act, long id, int tam, String destino) {
        try {
            Uri uri = ContentUris.withAppendedId(
                    MediaStore.Images.Media.EXTERNAL_CONTENT_URI, id);
            ContentResolver res = act.getContentResolver();
            Bitmap bmp = null;
            try {
                bmp = res.loadThumbnail(uri, new Size(tam, tam), null);
            } catch (Throwable t) {
                bmp = null;
            }
            if (bmp == null) {
                BitmapFactory.Options o = new BitmapFactory.Options();
                o.inJustDecodeBounds = true;
                InputStream in = res.openInputStream(uri);
                try {
                    BitmapFactory.decodeStream(in, null, o);
                } finally {
                    if (in != null) try { in.close(); } catch (Throwable t) { }
                }
                int muestra = 1;
                while (o.outWidth / muestra > tam * 2 || o.outHeight / muestra > tam * 2) {
                    muestra *= 2;
                }
                o.inJustDecodeBounds = false;
                o.inSampleSize = muestra;
                in = res.openInputStream(uri);
                try {
                    bmp = BitmapFactory.decodeStream(in, null, o);
                } finally {
                    if (in != null) try { in.close(); } catch (Throwable t) { }
                }
            }
            if (bmp == null) {
                return false;
            }
            // Recorte cuadrado centrado para la cuadrícula.
            int w = bmp.getWidth(), h = bmp.getHeight();
            int lado = Math.min(w, h);
            Bitmap cuadrada = bmp;
            if (w != h) {
                cuadrada = Bitmap.createBitmap(bmp, (w - lado) / 2, (h - lado) / 2, lado, lado);
            }
            File f = new File(destino);
            File madre = f.getParentFile();
            if (madre != null) {
                madre.mkdirs();
            }
            FileOutputStream out = new FileOutputStream(f);
            try {
                cuadrada.compress(Bitmap.CompressFormat.JPEG, 86, out);
                out.flush();
            } finally {
                out.close();
            }
            if (cuadrada != bmp) {
                cuadrada.recycle();
            }
            bmp.recycle();
            return true;
        } catch (Throwable t) {
            return false;
        }
    }

    /** Copia la foto `id` completa a `destino` (para guardar el avatar). */
    public static boolean copiarFoto(Activity act, long id, String destino) {
        InputStream in = null;
        OutputStream out = null;
        try {
            Uri uri = ContentUris.withAppendedId(
                    MediaStore.Images.Media.EXTERNAL_CONTENT_URI, id);
            in = act.getContentResolver().openInputStream(uri);
            if (in == null) {
                return false;
            }
            File f = new File(destino);
            File madre = f.getParentFile();
            if (madre != null) {
                madre.mkdirs();
            }
            out = new FileOutputStream(f);
            byte[] buf = new byte[65536];
            int n;
            while ((n = in.read(buf)) > 0) {
                out.write(buf, 0, n);
            }
            out.flush();
            return true;
        } catch (Throwable t) {
            return false;
        } finally {
            if (in != null) try { in.close(); } catch (Throwable t) { }
            if (out != null) try { out.close(); } catch (Throwable t) { }
        }
    }

    // ------------------------------------------------------------------
    // Copias de seguridad en Descargas/FemHeaven
    // ------------------------------------------------------------------

    private static final Uri COLECCION_DESCARGAS =
            MediaStore.Downloads.EXTERNAL_CONTENT_URI;
    private static final String CARPETA = "Download/FemHeaven/";

    /**
     * Guarda `datos` en Descargas/FemHeaven con el nombre dado. Devuelve
     * "" si fue bien o un mensaje de error.
     */
    public static String guardarDescarga(Activity act, String nombre, byte[] datos, String mime) {
        try {
            ContentResolver res = act.getContentResolver();
            Uri existente = null;
            Cursor c = null;
            try {
                c = res.query(
                        COLECCION_DESCARGAS,
                        new String[]{MediaStore.Downloads._ID},
                        MediaStore.Downloads.DISPLAY_NAME + "=? AND "
                                + MediaStore.Downloads.RELATIVE_PATH + " LIKE ?",
                        new String[]{nombre, "Download/FemHeaven%"},
                        null);
                if (c != null && c.moveToFirst()) {
                    existente = ContentUris.withAppendedId(COLECCION_DESCARGAS, c.getLong(0));
                }
            } finally {
                if (c != null) try { c.close(); } catch (Throwable t) { }
            }
            Uri uri;
            if (existente != null) {
                uri = existente;
            } else {
                ContentValues cv = new ContentValues();
                cv.put(MediaStore.Downloads.DISPLAY_NAME, nombre);
                cv.put(MediaStore.Downloads.MIME_TYPE, mime);
                cv.put(MediaStore.Downloads.RELATIVE_PATH, CARPETA);
                cv.put(MediaStore.Downloads.IS_PENDING, 1);
                uri = res.insert(COLECCION_DESCARGAS, cv);
                if (uri == null) {
                    return "Descargas rechazó el archivo";
                }
            }
            OutputStream out = res.openOutputStream(uri, "wt");
            if (out == null) {
                return "no pude abrir el archivo en Descargas";
            }
            try {
                out.write(datos);
                out.flush();
            } finally {
                out.close();
            }
            if (existente == null) {
                ContentValues fin = new ContentValues();
                fin.put(MediaStore.Downloads.IS_PENDING, 0);
                res.update(uri, fin, null, null);
            }
            return "";
        } catch (Throwable t) {
            return "error: " + t.getMessage();
        }
    }

    /** Copias en Descargas/FemHeaven: "id\tNombre\tfecha" por línea. */
    public static String[] listarCopias(Activity act) {
        List<String> out = new ArrayList<String>();
        Cursor c = null;
        try {
            ContentResolver res = act.getContentResolver();
            c = res.query(
                    COLECCION_DESCARGAS,
                    new String[]{
                            MediaStore.Downloads._ID,
                            MediaStore.Downloads.DISPLAY_NAME,
                            MediaStore.Downloads.DATE_MODIFIED
                    },
                    MediaStore.Downloads.DISPLAY_NAME + " LIKE ? AND "
                            + MediaStore.Downloads.RELATIVE_PATH + " LIKE ?",
                    new String[]{"%.zip", "Download/FemHeaven%"},
                    MediaStore.Downloads.DATE_MODIFIED + " DESC");
            while (c != null && c.moveToNext()) {
                String nombre = c.getString(1);
                if (nombre == null) {
                    continue;
                }
                out.add(c.getLong(0) + "\t" + nombre + "\t" + c.getLong(2));
            }
        } catch (Throwable t) {
            // devolvemos lo que haya
        } finally {
            if (c != null) try { c.close(); } catch (Throwable t) { }
        }
        return out.toArray(new String[0]);
    }

    /** Copia la descarga `id` al archivo `destino` (caché de la app). */
    public static boolean leerDescarga(Activity act, long id, String destino) {
        InputStream in = null;
        OutputStream out = null;
        try {
            Uri uri = ContentUris.withAppendedId(COLECCION_DESCARGAS, id);
            in = act.getContentResolver().openInputStream(uri);
            if (in == null) {
                return false;
            }
            File f = new File(destino);
            File madre = f.getParentFile();
            if (madre != null) {
                madre.mkdirs();
            }
            out = new FileOutputStream(f);
            byte[] buf = new byte[65536];
            int n;
            while ((n = in.read(buf)) > 0) {
                out.write(buf, 0, n);
            }
            out.flush();
            return true;
        } catch (Throwable t) {
            return false;
        } finally {
            if (in != null) try { in.close(); } catch (Throwable t) { }
            if (out != null) try { out.close(); } catch (Throwable t) { }
        }
    }
}
