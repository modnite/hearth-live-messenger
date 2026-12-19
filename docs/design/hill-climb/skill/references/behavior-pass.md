# Verify changed behavior

Exercise the changed flows on the last kept version with the project's normal browser tools. Check the actual layout in a real browser when placement matters. Use the agreed languages, themes and viewport sizes. Choose checks that apply to the changed surface.

- Navigate with keyboard and pointer. Check focus visibility, hover, activation, dismissal and focus return. Check input composition if Enter or Escape is intercepted.
- Resize and zoom while using the screen. Check clipping, wrapping and scrolling, including right-to-left layouts when in scope.
- For floating controls, keep them open while scrolling ancestors, moving the anchor, resizing a pane or changing content. Check placement near viewport edges and with the onscreen keyboard where applicable.
- For asynchronous changes, check slow loads, failures, retries and selection changes while the control is open.

Reproduce defects before fixing them. Use regression tests where practical. Recheck affected behavior after fixes. If a fix changes the judged appearance, recapture and rejudge within the agreed budget or report it as unverified. Request independent diff review only when authorized and useful. Report what you exercised and any material gaps.
