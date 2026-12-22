package com.yrfns.farhand.node

/** Why this phone should be on the network now. */
data class NodeNeed(
    /** The owner wants to be reached at any time. */
    val reachable: Boolean = false,
    /** A screen of the app shows. */
    val visible: Boolean = false,
    val sessions: Int = 0,
    val transfers: Int = 0,
) {
    val node get() = reachable || visible || sessions > 0 || transfers > 0

    /**
     * Whether Android has to be told, with a notification, so that it doesn't stop the app. A
     * screen that shows needs none.
     */
    val service get() = reachable || sessions > 0 || transfers > 0
}
