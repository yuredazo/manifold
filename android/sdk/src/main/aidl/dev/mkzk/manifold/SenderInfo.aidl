package dev.mkzk.manifold;

/** The hub overwrites [label] and [packageName] with the caller's real identity. New fields go at the end. */
parcelable SenderInfo {
    String name;
    String label;
    String packageName;
    int width = 0;
    int height = 0;
    int fps = 0;
    /** 0 none, 1 with the picture, 2 alone. */
    int sound = 0;
    boolean hasAlpha = false;
}
