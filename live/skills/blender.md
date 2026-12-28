words: blender, 3d
- Every part is one line made with the pattern from the BLENDER page: add; scale; name; material; color. Set up the view first with its second line. Start with the first line only in a new, unsaved file.
- Think in simple solids: cube, cylinder, uv_sphere, cone, torus. Big parts first. Parts must touch or overlap a little, or they float. z is up, the ground is z 0, the front is toward minus y.
- 8 to 15 parts are enough. Give each a clear name and its own color, so the owner can recognize it.
- Cube size=1 with scale (x,y,z) gives its real size in metres. A wheel is a cylinder with rotation=(1.5708,0,0).
- Tested parts, as shape | name | location | size or radius,depth | color:
  Car: cube Body (0,0,0.75) (4,1.7,0.7) red | cube Cabin (-0.2,0,1.35) (2,1.5,0.7) light blue | cylinder Wheel 1 to 4 at (1.25,-0.85,0.4) (-1.25,-0.85,0.4) (1.25,0.85,0.4) (-1.25,0.85,0.4) radius 0.4 depth 0.3 rotated, black | cube Light (2,-0.5,0.8) (0.1,0.3,0.2) yellow, and one at y 0.5
  Table: cube Top (0,0,1) (2.4,1.4,0.12) brown | cube Leg 1 to 4 at (1.05,-0.55,0.47) (-1.05,-0.55,0.47) (1.05,0.55,0.47) (-1.05,0.55,0.47) size (0.12,0.12,0.95) dark brown
  Snowman: uv_sphere Bottom (0,0,0.9) 1 white | Middle (0,0,2.2) 0.7 white | Head (0,0,3.15) 0.45 white | cone Nose (0,-0.6,3.15) radius1=0.08 depth 0.4 rotated (1.5708,0,0) orange | uv_sphere Eye 1 and 2 at (0.15,-0.4,3.3) (-0.15,-0.4,3.3) 0.06 black | cylinder Hat (0,0,3.7) radius 0.35 depth 0.5 black
  Tower (use view_distance = 26 and view_location z 4): cube Block (0,0,4) (3,3,8) grey | cube Window 1 to 6 at x -0.7 and 0.7, y -1.5, z 2, 4 and 6, size (0.7,0.1,0.9) blue | cube Door (0,-1.5,0.6) (0.8,0.1,1.2) brown
- Movement: bpy.context.object.keyframe_insert(data_path="location", frame=1), then change bpy.context.object.location and insert again with frame=60.
- Saving or rendering to a file needs the owner. Do it only when asked.
