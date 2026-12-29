"""Where everything stands in the window of the disk image, in points from its left upper corner. `draw.py` draws the ground by it and
`make.py` tells Finder."""

WIDTH = 720
VIEW = 460              # what is seen under the title bar; Finder's path bar, if it is on, takes the lowest 28
TITLE = 32              # the title bar of macOS 26 and later (28 before): Finder counts it into the window's height
PICTURE = (960, 780)    # the picture goes on to the right and below: a window made larger shows no bare ground

ICON = 160
TEXT = 13
APP = (180, 228)        # the middles of the icons
LINK = (540, 228)
TAG = (112, 101, 26)    # the tags under the names: width, how far below the middle of the icon (measured in Finder), height
BELOW = (360, 590)      # for a file that only those see who have hidden files shown
