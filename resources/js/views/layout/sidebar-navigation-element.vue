<script setup lang="ts">
import { useScreen } from '../../composables/useScreen'
import NavigationElement from '../../components/layout/NavigationElement.vue'

const screen = useScreen()
</script>

<template>
    <NavigationElement :entry="screen.state.entry" />
</template>
