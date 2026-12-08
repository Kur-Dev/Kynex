fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();

        // Ícono del .exe (el archivo debe estar en la raíz del proyecto)
        res.set_icon("icon.ico");

        // Nombre que muestra Windows (Administrador de tareas, Propiedades → Detalles, "Abrir con...")
        res.set("ProductName", "Kynex");
        res.set("FileDescription", "Kynex");

        // Opcionales: nombre interno y nombre original del archivo
        res.set("InternalName", "Kynex");
        res.set("OriginalFilename", "Kynex.exe");

        res.compile().expect("Error compilando recursos de Windows");

        // Recompilar los recursos si cambia el ícono o este archivo.
        // La ruta debe coincidir con la de set_icon (antes decía assets/icon.ico).
        println!("cargo:rerun-if-changed=icon.ico");
        println!("cargo:rerun-if-changed=build.rs");
    }
}
