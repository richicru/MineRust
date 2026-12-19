//! Biblioteca compartida entre el cliente (`minecraft-basico`) y el
//! servidor dedicado (`minerust-servidor`): criptografía propia, protocolo
//! binario y servidor TCP, sin dependencias de ventana/OpenGL para que el
//! servidor sea ligero y eficiente.
pub mod crypto;
pub mod net;
