package org.hearth.messenger.ui

import androidx.navigation.NavController

/**
 * Back one screen, but never off the bottom of the stack. Two quick taps on a Back arrow (or a tap and a swipe) used to pop
 * the chat and then "home" itself, leaving an empty NavHost: a white screen until a force close (che, beta5, Dec 19).
 */
fun NavController.back(): Boolean = previousBackStackEntry != null && popBackStack()
