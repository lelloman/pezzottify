<template>
  <div
    v-if="isOpen"
    ref="menu"
    class="container"
    :style="{ top: `${adjustedY}px`, left: `${adjustedX}px` }"
  >
    <div
      v-for="(item, index) in items"
      :key="item.name"
      class="contextMenuItem"
      @mouseenter="item.subMenu && startHoverTimer(item)"
      @mouseleave="clearHoverTimer"
      @click.stop="executeItemAction([index, item])"
    >
      <component
        :is="item.icon"
        v-if="item.icon"
        class="menuIcon"
      />

      <span>{{ item.name }}</span>

      <ChevronRight v-if="item.subMenu" class="menuIcon" />

      <div
        v-if="isSubMenuOpen && currentSubMenu === item"
        class="subMenu"
        :style="{ top: `${subMenuY}px`, left: `${subMenuX}px` }"
      >
        <div
          class="contextMenuItem"
          v-for="(subItem, subIndex) in item.subMenu()"
          :key="subItem.key ?? subIndex"
          @click.stop="executeSubItemAction([index, item], [subIndex, subItem])"
        >
          {{ subItem.name }}
        </div>
      </div>
    </div>
  </div>
</template>

<script setup>
import { watch, computed, useTemplateRef, ref, defineExpose } from "vue";
import ChevronRight from "@/components/icons/ChevronRight.vue";

defineProps({
  items: {
    type: Array,
    required: true,
  },
});

const menu = useTemplateRef("menu");

const contextData = ref({
  x: 0,
  y: 0,
  isOpen: false,
});

const isOpen = computed(() => contextData.value.isOpen);

const executeItemAction = ([index, item]) => {
  const hasSubmenu = item.subMenu !== undefined;
  console.log(
    "Executing item '" +
      item.name +
      "' action (hasSubmenu: " +
      hasSubmenu +
      ")",
  );
  if (hasSubmenu) return;

  item.action([index, item]);
  contextData.value.isOpen = false;
};

const executeSubItemAction = ([index, item], [subIndex, subItem]) => {
  const hasSubmenu = subItem.subMenu !== undefined;
  console.log(
    "Executing subItem '" +
      subItem.name +
      "' action " +
      (hasSubmenu ? " (hasSubmenu)" : ""),
  );
  if (hasSubmenu) return;

  subItem.action([index, item], [subIndex, subItem]);
  isSubMenuOpen.value = false;
  contextData.value.isOpen = false;
};

watch(
  () => contextData.value.isOpen,
  (isOpen) => {
    if (isOpen) {
      window.addEventListener("click", handleClickOutside, true);
      window.addEventListener("contextmenu", handleClickOutside, true);
      window.addEventListener("keydown", handleKeydown, true);
    } else {
      window.removeEventListener("click", handleClickOutside, true);
      window.removeEventListener("contextmenu", handleClickOutside, true);
      window.removeEventListener("keydown", handleKeydown, true);
    }
  },
);

const adjustedX = computed(() => {
  if (!menu.value) return;

  const menuWidth = menu.value.getBoundingClientRect().width;
  const viewportWidth = window.innerWidth;
  const x = contextData.value.x;
  return x + menuWidth > viewportWidth ? x - menuWidth : x;
});

const adjustedY = computed(() => {
  if (!menu.value) return;

  const menuHeight = menu.value.getBoundingClientRect().height;
  const viewportHeight = window.innerHeight;
  const y = contextData.value.y;
  return y + menuHeight > viewportHeight ? viewportHeight - menuHeight : y;
});

const handleClickOutside = (event) => {
  event.preventDefault();
  const isOutside = !menu.value.contains(event.target);
  if (isOutside) {
    contextData.value.isOpen = false;
    event.stopImmediatePropagation();
  }
};

const handleKeydown = (event) => {
  if (event.key === "Escape") {
    contextData.value.isOpen = false;
  }
};

const openMenu = (event) => {
  contextData.value = {
    x: event.clientX,
    y: event.clientY,
    isOpen: true,
  };
};

const isSubMenuOpen = ref(false);
const subMenuX = ref(0);
const subMenuY = ref(0);
let hoverTimer = null;
let currentSubMenu = null;

const startHoverTimer = (item) => {
  hoverTimer = setTimeout(() => {
    isSubMenuOpen.value = true;
    currentSubMenu = item;
    subMenuX.value = menu.value.getBoundingClientRect().right;
    subMenuY.value = menu.value.getBoundingClientRect().top;
  }, 400);
};

const clearHoverTimer = () => {
  clearTimeout(hoverTimer);
  isSubMenuOpen.value = false;
  currentSubMenu = null;
};

defineExpose({
  openMenu,
});
</script>

<style scoped>
.container {
  position: fixed;
  width: 220px;
  border: 0;
  border-radius: 4px;
  padding: 4px;
  box-shadow: var(--shadow-menu);
  background-color: var(--menu-background);
  z-index: 1000;
  display: flex;
  flex-direction: column;
  gap: 0;
}

.contextMenuItem {
  display: flex;
  flex-direction: row;
  min-height: 40px;
  border-radius: 2px;
  cursor: pointer;
  align-items: center;
  font-size: var(--text-sm);
  padding: 0 8px;
}

.menuIcon {
  width: 16px;
  height: 16px;
  flex-shrink: 0;
  fill: var(--text-subdued, #ddd);
  color: var(--text-subdued, #ddd);
}

.contextMenuItem span {
  flex: 1;
  padding: 0 8px;
}

.contextMenuItem:hover {
  background-color: var(--surface-hover);
}

.subMenu {
  z-index: 1001;
  position: fixed;
  width: 200px;
  border: 0;
  border-radius: 4px;
  padding: 4px;
  box-shadow: var(--shadow-menu);
  background-color: var(--menu-background);
  z-index: 1001;
  display: flex;
  flex-direction: column;
  gap: 0;
}
</style>
