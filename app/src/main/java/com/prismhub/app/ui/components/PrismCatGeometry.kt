package com.prismhub.app.ui.components

/**
 * Vector geometry of the PrismHub cat, traced (sub-pixel marching squares + RDP, ≤0.06 unit error)
 * from the 2048px brand master into a 100×100 unit box. The head is kept without eyes so the
 * eyes can be animated procedurally (open ellipse ⇄ "^" closed arc) and punched out as hollows.
 */
internal object PrismCatGeometry {
    const val VIEWPORT = 100f

    const val HEAD_PATH = "M93.26,82.52 L91.07,84.75 L88.47,86.94 L85.88,88.75 L83.51,90.18 L79.22,92.29 L76.46,93.40 L73.62,94.40 L69.81,95.48 L66.07,96.32 L61.20,97.11 L57.55,97.51 L52.60,97.78 L47.48,97.78 L42.53,97.51 L38.88,97.12 L33.85,96.30 L30.19,95.48 L26.46,94.43 L23.54,93.40 L20.78,92.29 L16.49,90.18 L13.19,88.15 L11.44,86.88 L9.09,84.91 L6.82,82.60 L5.76,81.33 L4.29,79.30 L2.81,76.79 L1.77,74.43 L1.05,72.32 L0.47,69.81 L0.14,67.21 L-0.01,62.01 L0.24,56.41 L0.87,50.65 L1.91,44.07 L2.23,31.25 L2.57,5.93 L2.66,5.11 L2.91,4.22 L3.49,3.23 L3.98,2.75 L4.63,2.40 L5.28,2.22 L6.33,2.22 L7.39,2.49 L8.28,2.90 L9.58,3.75 L20.62,13.01 L41.31,30.78 L43.18,32.16 L45.37,33.29 L47.48,33.94 L49.35,34.20 L55.76,34.20 L65.10,34.53 L72.81,35.10 L76.70,35.51 L81.74,36.25 L84.82,36.84 L90.75,38.55 L92.86,39.47 L94.40,40.29 L95.86,41.21 L96.92,42.01 L97.66,42.86 L98.05,43.75 L98.89,49.03 L99.45,53.17 L99.76,56.41 L99.98,60.39 L99.99,63.96 L99.84,67.45 L99.53,69.81 L99.05,71.92 L98.56,73.54 L97.84,75.41 L97.11,76.95 L95.81,79.14 L95.05,80.28Z"
    const val RIGHT_EAR_PATH = "M96.72,3.49 L97.03,4.06 L97.24,4.71 L97.43,6.01 L97.69,26.46 L97.95,39.04 L97.89,39.36 L94.56,37.41 L91.88,36.19 L87.26,34.80 L83.77,33.98 L79.22,33.25 L72.00,32.42 L65.10,31.93 L57.78,31.66 L57.81,31.49 L79.38,13.00 L90.42,3.75 L91.72,2.90 L92.61,2.49 L93.75,2.22 L94.81,2.23 L95.45,2.43 L96.04,2.76Z"

    // Open eye (ellipse) — left eye of the master; the right one mirrors it on the face axis.
    const val LEFT_EYE_CX = 33.40f
    const val RIGHT_EYE_CX = 67.00f
    const val EYE_CY = 63.15f
    const val EYE_RX = 6.70f
    const val EYE_RY = 9.65f

    // Closed "^" eye: stroke centerline (apex + half-width + drop) and stroke width of the master wink.
    const val CLOSED_HALF_WIDTH = 7.90f
    const val CLOSED_APEX_Y = 60.05f
    const val CLOSED_DROP = 7.15f
    const val CLOSED_STROKE = 6.20f
}
