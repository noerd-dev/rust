<template>
    <!-- All panels share one grid cell, so the height equals the tallest panel. -->
    <div class="grid min-h-0 grid-rows-1 not-last:mb-8 [&>*]:col-start-1 [&>*]:row-start-1">
        <slot />
    </div>
</template>
